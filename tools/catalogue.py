#!/usr/bin/env python3
"""Fabrique crates/core/data/catalogue.json et brisage.json à partir des fichiers de dofusdude (dofus3-main).

Usage : python3 -I tools/catalogue.py VERSION DOSSIER
DOSSIER contient MAPPED_ITEMS.json, MAPPED_ALMANAX.json, items.json, effects.json, recipes.json, jobs.json et fr.json de cette version.
"""
import json
import re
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

# Brisage : équipements qui se brisent (armes, tenues, bijoux, boucliers) et runes de forgemagie.
BREAKABLE = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 16, 17, 19, 20, 21, 22, 82, 114, 271}
RUNE = 78
HUNTING = 795  # « Arme de chasse » : ne donne pas de rune
refs = {ref["rid"]: ref["data"] for ref in load("items.json")["references"]["RefIds"] if ref.get("data")}
refs_by_id = {d["id"]: d for d in refs.values() if "typeId" in d and "m_flags" in d}
gear = {d["id"]: d for d in refs.values() if d.get("typeId") in BREAKABLE and "possibleEffects" in d and d["id"] in mapped}
runes = {d["id"]: d for d in refs.values() if d.get("typeId") == RUNE and "possibleEffects" in d and d["id"] in mapped}
effects = {e["id"]: e for e in rows("effects.json")}


def lines(item):
    """(effet, minimum, maximum) de chaque ligne. Un maximum nul veut dire « valeur fixe »."""
    dice = [refs[e["rid"]] for e in item["possibleEffects"]["Array"]]
    return [(d["actionId"], d["diceNum"], max(d["diceNum"], d["diceSide"])) for d in dice if "diceNum" in d]


def label(effect):
    text = french.get(str(effects[effect]["descriptionId"]), "")
    text = re.sub(r"\{\{.*?\}\}|<.*?>|#\d", " ", text)
    text = re.sub(r"\s+", " ", text).strip(" +")
    # « % Critique » se lit mieux « Critique % ».
    return f"{text[1:].strip()} %" if text.startswith("%") else text


# Pour chaque effet, ses runes de la plus petite à la plus grande : simple, Pa, Ra.
sizes = {}
for i, rune in runes.items():
    only = lines(rune)
    if len(only) == 1 and only[0][1] > 0 and only[0][0] != HUNTING and effects[only[0][0]]["effectPowerRate"] > 0:
        sizes.setdefault(only[0][0], []).append((only[0][1], i))
broken = {i: [l for l in lines(d) if l[0] in sizes and l[1] > 0] for i, d in gear.items()}
broken = {i: l for i, l in broken.items() if l}
crush = {
    # effet, nom, poids d'un point, [points, rune, ...]
    "runes": [[e, label(e), effects[e]["effectPowerRate"], [n for pair in sorted(s) for n in pair]] for e, s in sorted(sizes.items())],
    # objet : [effet, minimum, maximum, ...]
    "items": {i: [n for l in broken[i] for n in l] for i in sorted(broken)},
    # malus de ces effets, poids d'un point : le jeu leur donne un poids négatif, sauf aux pods
    "malus": sorted([o, abs(effects[o]["effectPowerRate"])] for o in (effects[e]["oppositeId"] for e in sizes) if o and o in effects),
}
used |= broken.keys() | runes.keys()

# Tout ce qui s'échange entre joueurs a un prix à suivre : pains, potions, parchemins, familiers, ressources…
EXCHANGEABLE = 1 << 2
WANTED = {0, 1, 2}  # équipements, consommables, ressources ; ni quêtes, ni apparats
names = {mapped[i]["name"]["fr"] for i in used}
for i in sorted(mapped):
    m = mapped[i]
    name = m["name"]["fr"]
    # Un nom en double désigne presque toujours une ancienne version de l'objet.
    if i not in used and m["type"]["categoryId"] in WANTED and refs_by_id.get(i, {}).get("m_flags", 0) & EXCHANGEABLE and name and name not in names:
        used.add(i)
        names.add(name)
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
crushed = target.with_name("brisage.json")
crushed.write_text(json.dumps(crush, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
print(f"{len(crush['items'])} objets à briser, {len(crush['runes'])} sortes de runes, {crushed.stat().st_size // 1024} Ko")
print(f"{len(out['items'])} objets, {len(out['recipes'])} recettes, {target.stat().st_size // 1024} Ko")
