"""A tabela do que é essencial na nota de estabilidade do Selo Prumo.

Baixa do IBGE (API pública, sem chave) o gasto das famílias por faixa de renda e a
variação do volume de cada atividade nas crises, e imprime as constantes de
backend/src/domain/stability/essential.rs prontas para colar (depois, `cargo fmt`).
A regra está em docs/selo.md, "A nota calculada".

Rodar quando sair uma Pesquisa de Orçamentos Familiares nova, trocando
SPENDING_PERIOD e, se mudarem, as tabelas e as categorias:

    python scripts/ibge_essential.py
"""

import json
import math
import sys
import urllib.request

API = "https://servicodados.ibge.gov.br/api/v3/agregados"

# Pesquisa de Orçamentos Familiares: a despesa média mensal da família (variável
# 1201) por tipo de despesa (classificação 12190) e por faixa de renda (339).
SPENDING_TABLES = ("6715", "6972")  # todas as despesas; o detalhe da alimentação
SPENDING_PERIOD = "2018"
INCOME_BANDS = ("47558", "47559", "47560", "47561", "47562", "47563", "47564")
TOTAL_CONSUMPTION = "103538"

# A variação acumulada do volume no ano, em percentual, em 2015, 2016 e 2020. Cada
# fonte: a tabela, a variável, a classificação das atividades, o que mais filtrar
# (o índice de volume, não o de receita) e os períodos.
YEARS_BY_MONTH = ("201512", "201612", "202012")
YEARS_BY_QUARTER = ("201504", "201604", "202004")
RETAIL = ("8883", "11710", "85", "11046[56736]", YEARS_BY_MONTH)  # comércio (PMC)
SERVICES = ("8688", "11625", "12355", "11046[56726]", YEARS_BY_MONTH)  # serviços (PMS)
INDUSTRY = ("8888", "11603", "544", None, YEARS_BY_MONTH)  # indústria (PIM)
ACCOUNTS = ("5932", "6562", "11255", None, YEARS_BY_QUARTER)  # contas nacionais
GDP = (ACCOUNTS, "90707")

UTILITIES = (ACCOUNTS, "90695")  # eletricidade, gás, água e esgoto
FAMILY_SERVICES = (SERVICES, "31396")  # educação, esporte, lazer
FOOD_INDUSTRY = (INDUSTRY, "129317")
PHARMACIES = (RETAIL, "103155")  # remédio, perfumaria e cosmético
CLOTHING_STORES = (RETAIL, "90673")
FURNITURE_STORES = (RETAIL, "31555")
OTHER_STORES = (RETAIL, "103158")
LODGING = (SERVICES, "56692")

# O mesmo nome na B3: segmento do comércio e subsetor com um segmento só, o da indústria.
MEDICINES = "Medicamentos e Outros Produtos"

# (subsetor da B3 onde o nome do segmento se repete, segmento, o que a família gasta
# com ele, a atividade do volume). Segmento fora da lista não tem gasto direto da
# família, e não é essencial.
SEGMENTS = (
    (None, "Energia Elétrica", ("8018",), UTILITIES),
    (None, "Água e Saneamento", ("8010",), UTILITIES),
    (None, "Gás", ("8022",), UTILITIES),
    (None, "Telecomunicações", ("8019", "8020", "8021"), (SERVICES, "39321")),
    ("Comércio e Distribuição", MEDICINES, ("103575",), PHARMACIES),
    (MEDICINES, MEDICINES, ("103575",), (INDUSTRY, "129330")),
    (
        None,
        "Serv.Méd.Hospit.,Análises e Diagnósticos",
        ("103576", "103578", "8013", "103580", "103581", "103582"),
        (ACCOUNTS, "90703"),
    ),
    ("Comércio e Distribuição", "Alimentos", ("103626",), (RETAIL, "103154")),
    (None, "Alimentos Diversos", ("103631", "103670"), FOOD_INDUSTRY),
    (None, "Carnes e Derivados", ("103654", "103661"), FOOD_INDUSTRY),
    (None, "Açucar e Alcool", ("103640", "103564"), FOOD_INDUSTRY),
    (None, "Cervejas e Refrigerantes", ("103680", "103681", "103696", "103698"), (INDUSTRY, "129318")),
    (None, "Produtos de Limpeza", ("8025",), (INDUSTRY, "56689")),
    (None, "Produtos de Cuidado Pessoal", ("103569",), PHARMACIES),
    (None, "Tecidos, Vestuário e Calçados", ("103554",), CLOTHING_STORES),
    (None, "Vestuário", ("103554",), (INDUSTRY, "129321")),
    (None, "Fios e Tecidos", ("103554",), (INDUSTRY, "129320")),
    (None, "Calçados", ("103558",), (INDUSTRY, "129322")),
    (None, "Acessórios", ("103559",), CLOTHING_STORES),
    (None, "Eletrodomésticos", ("111442",), (RETAIL, "31556")),
    (None, "Móveis", ("8026",), FURNITURE_STORES),
    (None, "Utensílios Domésticos", ("8026",), FURNITURE_STORES),
    (None, "Automóveis e Motocicletas", ("103566",), (INDUSTRY, "129338")),
    (None, "Distribuição de Combustíveis", ("103563", "103564"), (RETAIL, "90671")),
    (None, "Exploração, Refino e Distribuição", ("103563", "103564", "8022"), (INDUSTRY, "129326")),
    (None, "Serviços Educacionais", ("103586", "103587"), FAMILY_SERVICES),
    (None, "Restaurante e Similares", ("103692",), (SERVICES, "56693")),
    (None, "Hotelaria", ("8012",), LODGING),
    (None, "Viagens e Turismo", ("8012",), LODGING),
    (None, "Linhas Aéreas de Passageiros", ("8012",), (SERVICES, "31424")),
    (None, "Atividades Esportivas", ("8016",), FAMILY_SERVICES),
    (None, "Produção de Eventos e Shows", ("8016",), FAMILY_SERVICES),
    (None, "Bicicletas", ("8016",), OTHER_STORES),
    (None, "Brinquedos e Jogos", ("103593",), OTHER_STORES),
    (None, "Bancos", ("103614",), (ACCOUNTS, "90700")),
    (None, "Incorporações", ("103619", "103624"), (ACCOUNTS, "90694")),
    (None, "Computadores e Equipamentos", ("103594",), (RETAIL, "103157")),
)


def fetch(table, variable, periods, classifications):
    """As séries de uma tabela: as categorias de cada uma e os valores por período."""
    query = f"localidades=N1[all]&classificacao={'|'.join(classifications)}"
    url = f"{API}/{table}/periodos/{'|'.join(periods)}/variaveis/{variable}?{query}"
    with urllib.request.urlopen(url, timeout=60) as reply:
        body = json.load(reply)
    for result in body[0]["resultados"]:
        categories = {c["id"]: next(iter(c["categoria"])) for c in result["classificacoes"]}
        yield categories, result["series"][0]["serie"]


def number(text):
    """O número de uma célula; `None` nos símbolos do IBGE para "não há"."""
    try:
        return float(text)
    except ValueError:
        return None


def spending_by_band():
    """A despesa de cada tipo em cada faixa de renda."""
    items = {TOTAL_CONSUMPTION, *(item for _, _, items, _ in SEGMENTS for item in items)}
    wanted = [f"339[{','.join(INCOME_BANDS)}]", f"12190[{','.join(sorted(items))}]"]
    found = {}
    for table in SPENDING_TABLES:
        for categories, series in fetch(table, "1201", [SPENDING_PERIOD], wanted):
            value = number(series[SPENDING_PERIOD])
            if value is not None:
                found[categories["12190"], categories["339"]] = value
    return found


def elasticity(spending, items):
    """Quanto o gasto sobe, em %, quando o consumo total da família sobe 1%: a
    inclinação da reta entre os logaritmos dos dois, nas sete faixas de renda."""
    x = [math.log(spending[TOTAL_CONSUMPTION, band]) for band in INCOME_BANDS]
    y = [math.log(sum(spending.get((item, band), 0) for item in items)) for band in INCOME_BANDS]
    mean_x, mean_y = sum(x) / len(x), sum(y) / len(y)
    above = sum((a - mean_x) * (b - mean_y) for a, b in zip(x, y, strict=True))
    return above / sum((a - mean_x) ** 2 for a in x)


def volumes():
    """A variação de cada atividade nos três anos; `None` sem um deles."""
    activities = {}
    for source, activity in {GDP, *(volume for *_, volume in SEGMENTS)}:
        activities.setdefault(source, set()).add(activity)
    found = {}
    for source, wanted in activities.items():
        table, variable, classification, extra, periods = source
        filters = [f for f in (extra, f"{classification}[{','.join(sorted(wanted))}]") if f]
        for categories, series in fetch(table, variable, periods, filters):
            values = [number(series[period]) for period in periods]
            found[source, categories[classification]] = None if None in values else values
    return found


def tenths(values):
    return f"[{', '.join(str(round(value * 10)) for value in values)}]"


def rust(value):
    return json.dumps(value, ensure_ascii=False)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    spending, volume = spending_by_band(), volumes()
    print(f"const GDP: Crises = crises({tenths(volume[GDP])});\n")
    print(f"const SEGMENTS: [Segment; {len(SEGMENTS)}] = [")
    for subsector, segment, items, activity in SEGMENTS:
        engel = round(elasticity(spending, items) * 1000)
        change = f"Some({tenths(volume[activity])})" if volume[activity] else "None"
        start = f"within({rust(subsector)}, " if subsector else "segment("
        print(f"    {start}{rust(segment)}, {engel}, {change}),")
    print("];")


if __name__ == "__main__":
    main()
