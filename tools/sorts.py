#!/usr/bin/env python3
"""Fabrique ui/src/data/sorts.json : dégâts et limites de lancer des sorts de classe.

Usage : python3 -I tools/sorts.py VERSION DOSSIER [DOSSIER...]
Fichiers : fr, breeds, spells, spell_levels, item_sets, et dofus.sqlite pour les variantes.
"""
import json
import re
import sqlite3
import sys
from pathlib import Path

version, folders = sys.argv[1], [Path(p) for p in sys.argv[2:]]
target = Path(__file__).resolve().parent.parent / "ui/src/data/sorts.json"
place = lambda name: next(f / name for f in folders if (f / name).exists())
load = lambda name: json.loads(place(f"{name}.json").read_text(encoding="utf-8"))
rows = lambda name, field: [r["data"] for r in load(name)["references"]["RefIds"] if field in (r.get("data") or {})]
french = load("fr")
french = french.get("entries", french)
text = lambda key: re.sub(r"\s+", " ", french.get(str(key)) or "").strip()

# Neutre, terre, feu, eau, air, meilleur élément. Les vols de vie frappent autant.
ELEMENTS = {100: 0, 97: 1, 99: 2, 96: 3, 98: 4, 95: 0, 92: 1, 94: 2, 91: 3, 93: 4, 2822: 5}
# Puissance, dommages, critique, force, intelligence, chance, agilité.
BOOSTS = {138: 0, 112: 1, 115: 2, 118: 3, 126: 4, 123: 5, 119: 6}
# Cibles sans condition d'état : alliés, ennemis, monstres, invocations...
PLAIN = set("aAgGhHmMdDlLjJK")
SELF = {"C", "c", "a", "g"}

spells = {s["id"]: s for s in rows("spells", "spellLevels")}
levels = {l["id"]: l for l in rows("spell_levels", "spellId")}
base = sqlite3.connect(f"file:{place('dofus.sqlite')}?mode=ro", uri=True)
pairs = {}
for pair, spell in base.execute("select * from SpellVariantData_spellIds_junction order by 1, rowid"):
    pairs.setdefault(pair, []).append(spell)
breed_of = dict(base.execute("select id, breedId from SpellVariantData"))


def hits(effects):
    """Lignes de dégâts sans condition, et vrai si d'autres dépendent d'un état."""
    lines, depends = [], False
    for e in effects:
        if e["actionId"] not in ELEMENTS or e["triggers"] != "I" or e["duration"] or e["delay"]:
            continue
        mask = set(e["targetMask"].split(","))
        if not mask <= PLAIN or e["random"] or e["group"]:
            depends = True
        elif "A" in mask or "g" not in mask and "a" not in mask:
            lines.append([ELEMENTS[e["actionId"]], e["diceNum"], max(e["diceNum"], e["diceSide"])])
    return lines, depends


def boosts(effects):
    found = {}
    for e in effects:
        if e["actionId"] in BOOSTS and e["triggers"] == "I" and not e["delay"] and not e["random"] and e["duration"] and set(e["targetMask"].split(",")) & SELF and set(e["targetMask"].split(",")) <= SELF | PLAIN:
            kind = BOOSTS[e["actionId"]]
            found[kind] = found.get(kind, 0) + (e["diceNum"] + max(e["diceNum"], e["diceSide"])) // 2
    return [n for pair in sorted(found.items()) for n in pair]


breeds, count = [], 0
for b in sorted(rows("breeds", "shortNameId"), key=lambda b: text(b["shortNameId"])):
    own = []
    for pair, members in pairs.items():
        if breed_of[pair] != b["id"]:
            continue
        for i in members:
            grades = []
            for level in (levels[n] for n in spells[i]["spellLevels"]["Array"] if n in levels):
                (normal, depends), (critical, _) = hits(level["effects"]["Array"]), hits(level["criticalEffect"]["Array"])
                gains = boosts(level["effects"]["Array"])
                if (normal or gains) and level["apCost"] > 0:
                    grades.append([level["minPlayerLevel"], level["apCost"], level["minRange"], level["range"], level["maxCastPerTurn"],
                                   level["maxCastPerTarget"], level["minCastInterval"], level["criticalHitProbability"], normal, critical, gains, int(depends)])
            if grades:
                own.append([i, text(spells[i]["nameId"]), pair, grades])
                count += 1
    breeds.append([b["id"], text(b["shortNameId"]), own])
# classe, puis [sort, nom, paire de variantes, rangs [niveau, PA, portée mini, portée, par tour, par cible, relance, critique, lignes
# [élément, mini, maxi], lignes en critique, boosts [genre, valeur], 1 si d'autres dégâts dépendent d'un état]]
# Caractéristiques qui comptent pour frapper, plus les PA.
KEPT = {111, 112, 115, 118, 119, 123, 126, 138, 152, 154, 155, 157, 171, 186, 418, 419, 422, 424, 426, 428, 430, 2812}
raw = {r["rid"]: r["data"] for r in load("item_sets")["references"]["RefIds"] if r.get("data")}
sets = []
for s in (d for d in raw.values() if "items" in d):
    # Bonus pour 1 objet, 2 objets...
    steps = [[n for e in step["values"]["Array"] for n in (raw[e["rid"]]["actionId"], raw[e["rid"]].get("value") or raw[e["rid"]]["diceNum"]) if raw[e["rid"]]["actionId"] in KEPT] for step in s["effects"]["Array"]]
    if any(steps):
        sets.append([s["items"]["Array"], steps])
target.write_text(json.dumps({"version": version, "breeds": breeds, "sets": sets}, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
print(f"sorts.json : {target.stat().st_size // 1024} Ko, {len(breeds)} classes, {count} sorts, {len(sets)} panoplies")
