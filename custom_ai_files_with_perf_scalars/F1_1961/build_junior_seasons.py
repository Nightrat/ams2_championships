"""Builds custom_ai_files_with_perf_scalars/F1_196x/F-Junior.xml from the F1 1961-1965 pack.

Usage: py -I build_junior_seasons.py <pack roster> <overrides/formula_junior dir> <styles.tsv> <out root>

Each season keeps only the entries whose livery its base manifest (formula_junior<year>.xml)
declares - the 20 cars AMS2 fields once that manifest is the main one - and every block of them,
per-track ones included, gets a team and number annotation. Driving style goes on regular entries
and named stand-ins (a per-track block naming someone else), never on a per-track retune.
Every <aggression> above AGGRESSION_CAP is lowered to it, as cap_aggression.py does for the other
seasons: AMS2 1.7's AI divebombs the player on corner entry with the pack's higher values.
"""
import re
import sys
from pathlib import Path

pack_roster, overrides, styles_tsv, out_root = map(Path, sys.argv[1:5])

# livery -> (team, number or None). Numbers are the ones painted on the pack's textures.
TEAMS = {
    1961: {
        "Jim Clark": ("Lotus-Climax", 34), "Innes Ireland": ("Lotus-Climax", 32),
        "Henry Taylor": ("UDT Laystall", 16), "Stirling Moss": ("Rob Walker Racing", 14),
        "Graham Hill": ("BRM-Climax", 38), "Tony Brooks": ("BRM-Climax", 36),
        "Jackie Lewis": ("H&L Motors", 40), "Bruce McLaren": ("Cooper-Climax", 28),
        "Jack Brabham": ("Cooper-Climax", 30), "Maurice Trintignant": ("Scuderia Serenissima", 26),
        "John Surtees": ("Yeoman Credit", 24), "Roy Salvadori": ("Yeoman Credit", 25),
        "Masten Gregory": ("Camoradi", 44), "Dan Gurney": ("Porsche", 20),
        "Jo Bonnier": ("Porsche", 18), "Carel Godin de Beaufort": ("Ecurie Maarsbergen", None),
        "Wolfgang von Trips": ("Ferrari", 2), "Phil Hill": ("Ferrari", 4),
        "Richie Ginther": ("Ferrari", 6), "Lorenzo Bandini": ("Scuderia Centro Sud", 46),
    },
    1962: {
        "Jim Clark": ("Lotus-Climax", 34), "Trevor Taylor": ("Lotus-Climax", 33),
        "Innes Ireland": ("UDT Laystall", 11), "Masten Gregory": ("UDT Laystall", 12),
        "Graham Hill": ("BRM", 38), "Richie Ginther": ("BRM", 37),
        "Bruce McLaren": ("Cooper-Climax", 28), "Tony Maggs": ("Cooper-Climax", 30),
        "Jackie Lewis": ("Ecurie Galloise", 40), "Maurice Trintignant": ("Rob Walker Racing", 14),
        "John Surtees": ("Lola-Climax", 24), "Roy Salvadori": ("Lola-Climax", 25),
        "Jo Siffert": ("Ecurie Filipinetti", 19), "Dan Gurney": ("Porsche", 20),
        "Jo Bonnier": ("Porsche", 18), "Carel Godin de Beaufort": ("Ecurie Maarsbergen", None),
        "Phil Hill": ("Ferrari", 4), "Giancarlo Baghetti": ("Ferrari", 2),
        "Ricardo Rodríguez": ("Ferrari", 3), "Jack Brabham": ("Brabham-Climax", None),
    },
    1963: {
        "Graham Hill": ("BRM", 1), "Richie Ginther": ("BRM", 2),
        "Jim Clark": ("Lotus-Climax", 3), "Trevor Taylor": ("Lotus-Climax", 4),
        "Jack Brabham": ("Brabham-Climax", 5), "Dan Gurney": ("Brabham-Climax", 6),
        "John Surtees": ("Ferrari", 7), "Lorenzo Bandini": ("Ferrari", 8),
        "Bruce McLaren": ("Cooper-Climax", 9), "Tony Maggs": ("Cooper-Climax", 10),
        "Innes Ireland": ("BRP", 11), "Jim Hall": ("BRP", 12),
        "Jo Bonnier": ("Rob Walker Racing", 14), "Jo Siffert": ("Siffert Racing", 19),
        "Chris Amon": ("Reg Parnell Racing", 23), "Masten Gregory": ("Reg Parnell Racing", 24),
        "Phil Hill": ("ATS", 25), "Giancarlo Baghetti": ("ATS", 26),
        "Carel Godin de Beaufort": ("Ecurie Maarsbergen", None),
        "Tony Settember": ("Scirocco-BRM", 50),
    },
    1964: {
        "Jim Clark": ("Lotus-Climax", 1), "Peter Arundell": ("Lotus-Climax", 2),
        "Graham Hill": ("BRM", 3), "Richie Ginther": ("BRM", 4),
        "Jack Brabham": ("Brabham-Climax", 5), "Dan Gurney": ("Brabham-Climax", 6),
        "John Surtees": ("Ferrari", 7), "Lorenzo Bandini": ("Ferrari", 8),
        "Bruce McLaren": ("Cooper-Climax", 9), "Phil Hill": ("Cooper-Climax", 10),
        "Innes Ireland": ("BRP", 11), "Trevor Taylor": ("BRP", 12),
        "Mike Hailwood": ("Reg Parnell Racing", 14), "Chris Amon": ("Reg Parnell Racing", 15),
        "Jo Bonnier": ("Rob Walker Racing", 16), "Jo Siffert": ("Siffert Racing", 19),
        "Bob Anderson": ("DW Racing Enterprises", 22), "Maurice Trintignant": ("Trintignant BRM", 28),
        "Giancarlo Baghetti": ("Scuderia Centro Sud", 46), "Tony Maggs": ("Scuderia Centro Sud", 47),
    },
    1965: {
        "John Surtees": ("Ferrari", 1), "Lorenzo Bandini": ("Ferrari", 2),
        "Graham Hill": ("BRM", 3), "Jackie Stewart": ("BRM", 4),
        "Jim Clark": ("Lotus-Climax", 5), "Mike Spence": ("Lotus-Climax", 6),
        "Jack Brabham": ("Brabham-Climax", 7), "Dan Gurney": ("Brabham-Climax", 8),
        "Bruce McLaren": ("Cooper-Climax", 9), "Jochen Rindt": ("Cooper-Climax", 10),
        "Denny Hulme": ("Brabham-Climax", 14), "Jo Bonnier": ("Rob Walker Racing", 15),
        "Jo Siffert": ("Rob Walker Racing", 16), "Frank Gardner": ("John Willment Automobiles", 17),
        "Innes Ireland": ("Reg Parnell Racing", 22), "Richard Attwood": ("Reg Parnell Racing", 23),
        "Ronnie Bucknum": ("Honda", 25), "Richie Ginther": ("Honda", 26),
        "Bob Anderson": ("DW Racing Enterprises", 30), "Masten Gregory": ("Scuderia Centro Sud", 46),
    },
}

def styles():
    out = {}
    for line in styles_tsv.read_text(encoding="utf-8-sig").splitlines()[1:]:
        cols = line.split("\t")
        if len(cols) < 5 or not cols[0].strip():
            continue
        out[cols[0].strip()] = cols[1:5]
    return out

STYLE_TAGS = ["traction_skill", "brake_skill", "line_skill", "overdrive_style"]

AGGRESSION_CAP = 0.60
AGGRESSION = re.compile(r"(<aggression>\s*)([0-9]*\.?[0-9]+)(\s*</aggression>)")

def cap_aggression(block):
    # Same rule as cap_aggression.py: only values above the cap change, written as 0.60.
    return AGGRESSION.sub(
        lambda m: m.group(0) if float(m.group(2)) <= AGGRESSION_CAP
        else f"{m.group(1)}{AGGRESSION_CAP:.2f}{m.group(3)}",
        block,
    )

def style_of(name, year, table):
    # Season-qualified rows (Name@1991+, Name@-1980) win where they apply.
    for key, vals in table.items():
        if "@" not in key:
            continue
        who, span = key.split("@", 1)
        if who != name:
            continue
        if span.endswith("+") and year >= int(span[:-1]):
            return vals
        if span.startswith("-") and year <= int(span[1:]):
            return vals
    return table.get(name, ["0.50"] * 4)

text = pack_roster.read_text(encoding="utf-8-sig").replace("\r\n", "\n")
blocks = list(re.finditer(r"[ \t]*<driver\b[^>]*>.*?</driver>\n", text, re.S))
header = text[: blocks[0].start()]
footer = "</custom_ai_drivers>\n"
style_table = styles()

for year, teams in TEAMS.items():
    manifest = (overrides / f"formula_junior{year}.xml").read_text(encoding="utf-8-sig")
    base = re.findall(r'<LIVERY_OVERRIDE[^>]*NAME="([^"]*)"', manifest)
    want = {f"{who} {year}": tn for who, tn in teams.items()}
    assert sorted(base) == sorted(want), (year, sorted(set(base) ^ set(want)))
    regular_name = {}
    kept = []
    for m in blocks:
        b = m.group(0)
        livery = re.search(r'livery_name="([^"]*)"', b).group(1)
        if livery not in want:
            continue
        tracks = 'tracks="' in b.split(">", 1)[0]
        name = re.search(r"<name>(.*?)</name>", b)
        name = name.group(1).strip() if name else None
        if not tracks:
            regular_name[livery] = name
        kept.append((livery, tracks, name, b))
    assert len(regular_name) == 20, (year, len(regular_name))
    out = []
    for livery, tracks, name, b in kept:
        team, number = want[livery]
        open_end = b.index(">") + 1
        notes = f"\n\t\t<!-- team: {team} -->"
        if number is not None:
            notes += f"\n\t\t<!-- number: {number} -->"
        b = b[:open_end] + notes + b[open_end:]
        stand_in = tracks and name is not None and name != regular_name[livery]
        if not tracks or stand_in:
            vals = style_of(name, year, style_table)
            tags = "".join(f"\t\t<{t}>{v}</{t}>\n" for t, v in zip(STYLE_TAGS, vals))
            close = b.rindex("\t</driver>")
            b = b[:close] + tags + b[close:]
        out.append(cap_aggression(b))
    head = header.replace(
        '<?xml version="1.0" encoding="UTF-8"?>\n',
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f"<!-- season: {year} -->\n"
        f"<!-- The {year} grid of the F1 1961-1965 pack (V1.07): the 20 cars its\n"
        f"     formula_junior{year}.xml fields, with team and number annotations (from the\n"
        "     numbers painted on the pack's cars) and driving styles from driving_styles.tsv. -->\n",
        1,
    )
    assert head != header
    doc = head + "".join(out) + footer
    dest = out_root / f"F1_{year}" / "F-Junior.xml"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(b"\xef\xbb\xbf" + doc.replace("\n", "\r\n").encode("utf-8"))
    print(year, len(out), "blocks", dest)
