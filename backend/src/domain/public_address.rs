//! O endereço de fora que o servidor pode buscar quando quem o escolheu foi um
//! feed ou uma página de terceiro (a imagem e a matéria dos portais). Sem esta
//! regra, um feed com `https://10.0.0.1/` faria o Prumo pedir por ele dentro da
//! rede do cluster.
//!
//! Vale em dois momentos: no endereço escrito ([`public_url`]) e em cada IP que o
//! nome resolve ([`is_public`]), a cada pedido e a cada redirecionamento. Conferir
//! só o nome não basta: o nome de fora pode apontar para um IP de dentro.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use reqwest::Url;

/// O maior endereço aceito, o mesmo das colunas que o guardam.
pub const MAX_URL: usize = 1_000;

/// O endereço, se é `https` na porta 443, por nome (nunca por IP) e sem senha
/// embutida. O que vem depois do `#` não vai para o servidor e sai daqui.
pub fn public_url(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw.trim()).ok()?;
    let by_name = matches!(url.domain(), Some(name) if name.contains('.'));
    let ok = url.scheme() == "https"
        && by_name
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none();
    url.set_fragment(None);
    (ok && url.as_str().len() <= MAX_URL).then_some(url)
}

/// Os blocos do IPv4 que não são a internet, `(rede, bits)`: a própria rede,
/// privados, CGNAT, loopback, link-local (o dos metadados de nuvem), testes,
/// documentação, 6to4, multicast e reservados.
const PRIVATE_V4: [(Ipv4Addr, u32); 15] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 88, 99, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let address = u32::from(ip);
    !PRIVATE_V4
        .iter()
        .any(|(network, bits)| (address ^ u32::from(*network)) >> (32 - bits) == 0)
}

/// No IPv6 só o bloco global (`2000::/3`) é internet. Dele saem a documentação
/// (`2001:db8::/32`), os túneis que levam um IPv4 dentro (`2002::/16` e
/// `2001::/32`) e o resto de `2001::/23`, reservado a protocolos.
fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let [first, second, ..] = ip.segments();
    let global = first & 0xe000 == 0x2000;
    let reserved = first == 0x2001 && (second < 0x0200 || second == 0x0db8);
    global && !reserved && first != 0x2002
}

/// O IP é da internet, e não daqui de dentro.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_named_https_address_on_the_standard_port_passes() {
        for (raw, expected) in [
            (
                "https://portal.example/a?b=1#c",
                Some("https://portal.example/a?b=1"),
            ),
            (
                " https://portal.example:443/ ",
                Some("https://portal.example/"),
            ),
            ("http://portal.example/", None),
            ("https://portal.example:8443/", None),
            ("https://10.0.0.1/", None),
            ("https://8.8.8.8/", None),
            ("https://2130706433/", None),
            ("https://0x7f.1/", None),
            ("https://[::1]/", None),
            ("https://localhost/", None),
            ("https://kubernetes/", None),
            ("https://user:pass@portal.example/", None),
            ("https://user@portal.example/", None),
            ("file:///etc/passwd", None),
            ("ftp://portal.example/", None),
            ("//portal.example/a", None),
            ("", None),
        ] {
            let url = public_url(raw);
            assert_eq!(url.as_ref().map(Url::as_str), expected, "{raw}");
        }
        let long = format!("https://portal.example/{}", "a".repeat(MAX_URL));
        assert_eq!(public_url(&long), None);
    }

    #[test]
    fn an_inside_address_is_never_public() {
        for inside in [
            "0.0.0.0",
            "10.42.0.7",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.10",
            "198.19.0.1",
            "203.0.113.9",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:10.0.0.1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001::1",
            "2001:db8::1",
            "2002:a00:1::1",
        ] {
            assert!(!is_public(inside.parse().unwrap()), "{inside}");
        }
        for outside in [
            "1.1.1.1",
            "9.255.255.255",
            "11.0.0.0",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.167.255.255",
            "223.255.255.255",
            "::ffff:8.8.8.8",
            "2001:4860:4860::8888",
            "2606:4700:4700::1111",
            "2804:14c::1",
        ] {
            assert!(is_public(outside.parse().unwrap()), "{outside}");
        }
    }
}
