#!/usr/bin/env python3
"""Fabrique crates/core/data/catalogue.json à partir des fichiers de dofusdude (dofus3-main).

Usage : python3 -I tools/catalogue.py VERSION DOSSIER
DOSSIER contient MAPPED_ITEMS.json, MAPPED_ALMANAX.json, items.json, recipes.json, jobs.json et fr.json de cette version.
"""
import json
import sys
from pathlib import Path

version, source = sys.argv[1], Path(sys.argv[2])


def load(name):
    return json.loads((source / name).read_text(encoding="utf-8"))


def rows(name):
    return [ref["data"] for ref in load(name)["references"]["RefIds"] if ref.get("data")]


mapped = {i["ankama_id"]: i for i in load("MAPPED_ITEMS.json")}
ratios = {i["id"]: i["craftXpRatio"] for i in rows("items.json") if "craftXpRatio" in i and "typeId" in i}
recipes = rows("recipes.json")
french = load("fr.json")
french = french.get("entries", french)

used = {r["resultId"] for r in recipes} | {i for r in recipes for i in r["ingredientIds"]["Array"]}
# Les offrandes de l'Almanax ont aussi un prix à suivre.
used |= {a["offering"]["itemId"] for a in load("MAPPED_ALMANAX.json")} & mapped.keys()
kinds = sorted({mapped[i]["type"]["name"]["fr"] for i in used})
sets = {}
for i in sorted({r["resultId"] for r in recipes}):
    if (parent := mapped[i].get("parentSet")) and mapped[i]["hasParentSet"]:
        sets.setdefault(parent["name"]["fr"], []).append(i)
out = {
    "version": version,
    "kinds": kinds,
    "jobs": {j["id"]: french[str(j["nameId"])] for j in rows("jobs.json")},
    # id, nom, niveau, type, icône, équipement (vendu à la pièce)
    "items": [
        [i, m["name"]["fr"], m["level"], kinds.index(m["type"]["name"]["fr"]), m["iconId"], int(m["type"]["categoryId"] == 0)]
        for i, m in ((i, mapped[i]) for i in sorted(used))
    ],
    # nom, objets fabricables
    "sets": sorted(sets.items()),
    # objet, métier, niveau, ratio d'XP (-1 : aucun), [ingrédient, quantité, ...]
    "recipes": [
        [r["resultId"], r["jobId"], r["resultLevel"], ratios[r["resultId"]],
         [n for pair in zip(r["ingredientIds"]["Array"], r["quantities"]["Array"]) for n in pair]]
        for r in sorted(recipes, key=lambda r: r["resultId"])
    ],
}
target = Path(__file__).resolve().parent.parent / "crates/core/data/catalogue.json"
target.write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
print(f"{len(out['items'])} objets, {len(out['recipes'])} recettes, {target.stat().st_size // 1024} Ko")
