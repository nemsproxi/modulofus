#!/usr/bin/env python3
"""Fabrique ui/src/data/{lieux,almanax,archimonstres}.json à partir des fichiers du jeu.

Usage : python3 -I tools/monde.py VERSION DOSSIER [DOSSIER...]
Fichiers de dofusdude/dofus3-main : fr, npcs, quests, quest_objectives, quest_steps, maps_information, subareas,
monsters, dungeons, MAPPED_ALMANAX. Fichiers de ledouxm/dofus-sqlite : waypointsdata, hintsdata, hintcategoriesdata,
worldmapsdata, monsterminibossesdata.

Aucune position n'est inventée : un PNJ sans position dans les fichiers est absent du résultat.
"""
import json
import re
import sys
from pathlib import Path

version, folders = sys.argv[1], [Path(p) for p in sys.argv[2:]]
target = Path(__file__).resolve().parent.parent / "ui/src/data"


def load(name):
    path = next(f / f"{name}.json" for f in folders if (f / f"{name}.json").exists())
    return json.loads(path.read_text(encoding="utf-8"))


def rows(name, field):
    return [r["data"] for r in load(name)["references"]["RefIds"] if field in (r.get("data") or {})]


french = load("fr")
french = french.get("entries", french)


def text(key):
    value = french.get(str(key)) or ""
    value = re.sub(r"\{\{[^{}]*?::(.*?)\}\}", r"\1", value)
    return re.sub(r"\s+", " ", re.sub(r"<[^>]*>", "", value)).strip()


def write(name, value):
    path = target / f"{name}.json"
    path.write_text(json.dumps(value, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{path.name} : {path.stat().st_size // 1024} Ko")


maps = {m["id"]: m for m in rows("maps_information", "posX") if m["id"]}
areas = {a["id"]: a for a in rows("subareas", "nameId")}
worlds = {w["id"]: text(w["nameId"]) for w in rows("worldmapsdata", "nameId")}

kinds = ["PNJ", "Zaap"]
places = set()


def add(kind, name, map_id, level=0):
    place = maps.get(map_id)
    if not name or not place:
        return
    if kind not in kinds:
        kinds.append(kind)
    zone = text(areas.get(place["subAreaId"], {}).get("nameId"))
    # Monde 1 : la carte principale. -1 : l'intérieur d'un bâtiment.
    world = {1: "", -1: "intérieur"}.get(place["worldMap"], worlds.get(place["worldMap"], "autre carte"))
    # Cartes de scènes et de quêtes, hors du monde : leurs coordonnées ne mènent nulle part.
    if world == "Mappemondes" or zone in ("Domaine des dieux", "Ankama"):
        return
    places.add((kinds.index(kind), name, place["posX"], place["posY"], zone, world, level))


npcs = {n["id"]: text(n["nameId"]) for n in rows("npcs", "nameId")}
for quest in rows("quests", "startPosition"):
    for start in quest["startPosition"]["Array"]:
        add("PNJ", npcs.get(start["npcId"]), start["mapId"])
for goal in rows("quest_objectives", "typeId"):
    if goal["typeId"] in (1, 2, 3, 9, 12):
        add("PNJ", npcs.get(goal["parameters"]["parameter0"]), goal["mapId"])
for zaap in rows("waypointsdata", "mapId"):
    if zaap["activated"]:
        add("Zaap", text(areas[zaap["subAreaId"]]["nameId"]), zaap["mapId"])

levels = {d["entranceMapId"]: d["optimalPlayerLevel"] for d in rows("dungeons", "entranceMapId")}
categories = {c["id"]: text(c["nameId"]) for c in rows("hintcategoriesdata", "nameId")}
for hint in rows("hintsdata", "categoryId"):
    kind = categories[hint["categoryId"]]
    add(kind, text(hint["nameId"]), hint["mapId"], levels.get(hint["mapId"], 0) if kind == "Donjons" else 0)

write("lieux", {"version": version, "kinds": kinds, "places": sorted(places)})
for i, kind in enumerate(kinds):
    print(f"  {kind} : {len({p[1] for p in places if p[0] == i})} noms, {sum(p[0] == i for p in places)} positions")

days = [
    [day, a["offering"]["itemId"], a["offering"]["itemName"]["fr"], a["offering"]["quantity"], a["offeringReceiver"],
     re.sub(r"\s+", " ", re.sub(r"\{\{[^{}]*?::(.*?)\}\}", r"\1", a["bonus"]["fr"])).strip(), a.get("rewardKamas") or 0]
    for a in load("MAPPED_ALMANAX") for day in a["days"] or []
]
write("almanax", {"version": version, "days": sorted(days)})
print(f"  {len(days)} jours, du {min(days)[0]} au {max(days)[0]}")

# L'éternelle moisson (quête 439) donne la liste officielle.
steps = set(next(q for q in rows("quests", "stepIds") if q["id"] == 439)["stepIds"]["Array"])
wanted = {g["parameters"]["parameter1"] for g in rows("quest_objectives", "typeId") if g["stepId"] in steps}
monsters = {m["id"]: m for m in rows("monsters", "grades")}
normal = {b["id"]: b["monsterReplacingId"] for b in rows("monsterminibossesdata", "monsterReplacingId")}
found = []
for i in sorted(wanted & normal.keys()):
    m, base = monsters[i], monsters.get(normal[i])
    zones = m["subareas"]["Array"] or (base or {"subareas": {"Array": []}})["subareas"]["Array"]
    grades = [g["level"] for g in m["grades"]["Array"]] if isinstance(m["grades"], dict) else [g["level"] for g in m["grades"]]
    found.append([i, text(m["nameId"]), text(base["nameId"]) if base else "", min(grades), max(grades),
                  sorted({text(areas[z]["nameId"]) for z in zones if z in areas} - {""})])
write("archimonstres", {"version": version, "monsters": sorted(found, key=lambda f: (f[3], f[1]))})
print(f"  {len(found)} archimonstres, {sum(not f[5] for f in found)} sans zone")

# Butin et récolte, pour les objets du catalogue des prix.
catalogue = json.loads((target.parent.parent.parent / "crates/core/data/catalogue.json").read_text(encoding="utf-8"))
known = {i[0]: i[1] for i in catalogue["items"]}
zones, zone_index = [], {}


def zone(i):
    name = text(areas[i]["nameId"]) if i in areas else ""
    if name and name not in zone_index:
        zone_index[name] = len(zones)
        zones.append(name)
    return zone_index.get(name)


def zone_list(ids):
    return sorted({z for z in map(zone, ids) if z is not None})


drops, beasts = {}, {}
for m in monsters.values():
    for d in m["drops"]["Array"]:
        if d["objectId"] not in known or not text(m["nameId"]):
            continue
        # Un taux nul est un grade qui n'existe pas.
        rates = [r for r in d["percentDropsForGrades"]["Array"] or [d["minDropPercentage"], d["maxDropPercentage"]] if r > 0]
        if not rates:
            continue
        low, high = round(min(rates), 3), round(max(rates), 3)
        beasts[m["id"]] = m
        # Un même monstre peut avoir plusieurs lignes pour un objet : la meilleure est gardée, sans condition d'abord.
        row = (int(d["hasCriterions"]), -high, low, m["id"])
        lines = drops.setdefault(d["objectId"], {})
        lines[m["id"]] = min(lines.get(m["id"], row), row)
harvest = {}
for a in areas.values():
    for i in a["harvestables"]["Array"]:
        if i in known:
            harvest.setdefault(i, set()).add(a["id"])


def beast(m):
    grades = [g["level"] for g in m["grades"]["Array"]]
    return [text(m["nameId"]), min(grades, default=0), max(grades, default=0), zone_list(m["subareas"]["Array"])]


write("butin", {
    "version": version,
    "monsters": {i: beast(m) for i, m in sorted(beasts.items())},
    # objet, nom, [monstre, taux mini, taux maxi, sous condition], zones de récolte
    "items": [
        [i, known[i], [[m, low, -high, cond] for cond, high, low, m in sorted(drops.get(i, {}).values())], zone_list(harvest.get(i, ()))]
        for i in sorted(drops.keys() | harvest.keys())
    ],
    "zones": zones,
})
print(f"  {len(drops)} objets sur des monstres, {len(harvest)} à récolter, {len(beasts)} monstres")
