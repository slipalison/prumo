//! O Postgres 17 dos testes de integração: um contêiner por processo de teste, e um
//! banco novo por teste, copiado de um modelo que já passou pelas migrações.
//!
//! Subir o contêiner e rodar as migrações custa uns segundos, e são centenas de
//! testes: um servidor para cada um era a maior parte do tempo da suíte na esteira.
//! O isolamento é o mesmo, porque cada teste continua com o banco só dele, e a trava
//! consultiva (`pg_advisory_lock`) também é por banco. O que o teste **não** pode
//! supor é que o servidor seja só dele: quem olha `pg_stat_activity` filtra por
//! `current_database()`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Weak};

use prumo::store::Store;
use sqlx::{Connection, PgConnection, PgPool};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, ImageExt};
use testcontainers_modules::postgres::Postgres;
use tokio::runtime::Runtime;
use tokio::sync::Mutex;

/// O banco que já passou pelas migrações, de onde os outros são copiados.
const TEMPLATE: &str = "modelo";

/// Cada `#[tokio::test]` tem o próprio runtime, que morre com ele. O contêiner
/// atravessa os testes, então sobe e desce neste.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime do postgres dos testes")
});

/// O servidor no ar. A referência é fraca: quem o segura são os testes, e o último a
/// acabar derruba o contêiner (um `static` nunca é solto, e ele ficaria para trás).
static SHARED: Mutex<Weak<Server>> = Mutex::const_new(Weak::new());

pub struct Server {
    /// `None` só enquanto o servidor desce.
    container: Option<ContainerAsync<Postgres>>,
    /// O endereço até a barra: falta o nome do banco.
    base: String,
    created: AtomicUsize,
}

impl Drop for Server {
    fn drop(&mut self) {
        let Some(container) = self.container.take() else {
            return;
        };
        // Numa thread própria: quem solta o servidor está dentro do runtime do teste, e
        // de lá não se espera por outro.
        let removed = std::thread::spawn(move || RUNTIME.block_on(container.rm()));
        if !matches!(removed.join(), Ok(Ok(()))) {
            eprintln!("contêiner do postgres não removido");
        }
    }
}

impl Server {
    /// O servidor deste processo, no ar ou subindo agora.
    pub async fn shared() -> Arc<Self> {
        let mut shared = SHARED.lock().await;
        if let Some(server) = shared.upgrade() {
            return server;
        }
        let started = RUNTIME.spawn(Self::start()).await;
        let server = Arc::new(started.expect("postgres no docker"));
        *shared = Arc::downgrade(&server);
        server
    }

    async fn start() -> Self {
        let container = Postgres::default()
            .with_tag("17-alpine")
            // Os pools dos testes que rodam juntos somam mais que as 100 do padrão.
            .with_cmd(["-c", "fsync=off", "-c", "max_connections=400"])
            .start()
            .await
            .expect("postgres no docker");
        let port = container.get_host_port_ipv4(5432).await.expect("porta");
        let host = container.get_host().await.expect("host").to_string();
        // A porta acima é a do IPv4, e no Windows `localhost` tenta antes o IPv6: dois
        // segundos perdidos em cada conexão.
        let host = if host == "localhost" {
            "127.0.0.1"
        } else {
            &host
        };
        let server = Self {
            container: Some(container),
            base: format!("postgres://postgres:postgres@{host}:{port}/"),
            created: AtomicUsize::new(0),
        };
        server.create(&format!("create database {TEMPLATE}")).await;
        let pool = PgPool::connect(&server.url(TEMPLATE))
            .await
            .expect("modelo");
        let store = Store::from_pool(pool.clone());
        store.migrate().await.expect("migracoes");
        // Só se copia de um banco sem ninguém conectado.
        pool.close().await;
        server
    }

    fn url(&self, database: &str) -> String {
        format!("{}{database}", self.base)
    }

    async fn create(&self, statement: &str) {
        let mut admin = PgConnection::connect(&self.url("postgres"))
            .await
            .expect("conexao");
        sqlx::raw_sql(sqlx::AssertSqlSafe(statement))
            .execute(&mut admin)
            .await
            .expect("banco do teste");
        admin.close().await.expect("conexao");
    }

    /// Um banco novo com as migrações, só do teste que pediu. Devolve o endereço.
    pub async fn database(&self) -> String {
        let name = format!("teste_{}", self.created.fetch_add(1, Ordering::Relaxed));
        self.create(&format!("create database {name} template {TEMPLATE}"))
            .await;
        self.url(&name)
    }
}
