#!/usr/bin/env python3
"""Fills games.json from seed.json: what public sources say about each game.

  fetch.py [--cache <folder>]

Asks Steam's public store API, PCGamingWiki's page API and the Are We Anti-Cheat
Yet list; it signs in to nothing and downloads no game. Every fact is
{"value", "status", "source"}. "verified" means that the source says so on the
date in the file, not that anyone here ran the game; "unverified" means that no
source says it, and is also what a missing anti-cheat gets: a list that doesn't
name a game proves nothing. "graphics_api" covers every system the page
describes, so OpenGL beside Direct3D is often the Mac or Linux version's.
"""

import argparse
import datetime
import html
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).parent
STEAM = "https://store.steampowered.com/api/appdetails?cc=us&l=en&appids={}"
WIKI = "https://www.pcgamingwiki.com/w/api.php?action=parse&prop=wikitext%7Crevid&redirects=1&format=json&page={}"
ANTI_CHEAT = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json"


def fetch(url, cache, name, pause):
    path = cache / name
    if not path.exists():
        time.sleep(pause)
        request = urllib.request.Request(url, headers={"User-Agent": "game-facts-fetch/1.0"})
        with urllib.request.urlopen(request, timeout=30) as response:
            path.write_bytes(response.read(32 << 20))
    return json.loads(path.read_text())


def fact(value, source):
    return {"value": value, "status": "verified", "source": source}


def unknown(note=None):
    return {"value": None, "status": "unverified", **({"note": note} if note else {})}


def plain(name):
    return re.sub(r"[^a-z0-9]", "", name.lower())


def listed_anti_cheat(entries, number, names):
    """What the anti-cheat list says. Its app ids aren't all right (one names
    another game), so an entry counts only when its name fits as well."""
    names = {plain(name) for name in names if name}
    by_name = [entry for entry in entries if plain(entry["name"]) in names]
    by_id = [entry for entry in entries if str((entry.get("storeIds") or {}).get("steam") or "") == str(number)]
    known = next((entry for entry in by_name if entry["anticheats"]), None)
    if known:
        return fact(known["anticheats"], "https://areweanticheatyet.com/")
    strangers = [entry["name"] for entry in by_id if entry not in by_name]
    note = "not on areweanticheatyet.com; that isn't proof of none"
    return unknown(note + (f". The list gives this app id to {strangers[0]}, so check by hand" if strangers else ""))


def field(text, name):
    """A template field's value, without references, links or comments."""
    found = re.search(r"^\s*\|\s*" + re.escape(name) + r"\s*=[ \t]*(.*)$", text, re.M | re.I)
    if not found:
        return ""
    value = re.sub(r"<ref.*?(/>|</ref>|$)|<!--.*?-->", "", found.group(1))
    value = re.sub(r"\[\[(?:[^|\]]*\|)?([^\]]*)\]\]", r"\1", value)
    return html.unescape(re.sub(r"\{\{[^}]*\}\}|<[^>]+>", " ", value)).strip()


def steam_facts(game, answer, link):
    data = answer[str(game["steam_app_id"])]
    if not data.get("success"):
        return {"listed_on_steam": {"value": False, "status": "verified", "source": link}}
    data = data["data"]
    needs = data.get("pc_requirements") or {}
    text = html.unescape(re.sub(r"<[^>]+>", " ", (needs.get("minimum", "") if isinstance(needs, dict) else "")))
    size = re.search(r"(?:Storage|Hard (?:Disk|Drive)(?: Space)?)\s*:?\s*([\d.,]+)\s*(GB|MB)", text, re.I)
    controller = data.get("controller_support")
    tags = [entry["description"] for entry in data.get("categories", [])]
    if not controller:
        controller = next((word for word in ("full", "partial") if any(tag.lower() == f"{word} controller support" for tag in tags)), None)
    facts = {
        "name": fact(data["name"], link), "listed_on_steam": fact(True, link), "released_on_steam": fact(data["release_date"]["date"], link),
        "size": fact(f"{size.group(1)} {size.group(2).upper()}", link) if size else unknown(),
        "controller_on_steam": fact(controller, link) if controller else unknown("Steam lists no controller support"),
        "native_mac_version": fact(data["platforms"]["mac"], link), "free": fact(data["is_free"], link),
        "valve_anti_cheat": fact(any("Valve Anti-Cheat" in tag for tag in tags), link),
        "drm_notice": fact(data["drm_notice"], link) if data.get("drm_notice") else unknown("Steam's page has no notice"),
        "account_notice": fact(data["ext_user_account_notice"], link) if data.get("ext_user_account_notice") else unknown("Steam's page has no notice"),
    }
    return facts


def wiki_facts(game, answer, link):
    if "error" in answer:
        return None, "PCGamingWiki has no such page"
    text = answer["parse"]["wikitext"]["*"]
    ids = re.findall(r"\d+", field(text, "steam appid") + " " + field(text, "steam appid side"))
    rows = re.findall(r"\{\{Availability/row\s*\|\s*Steam\s*\|\s*([\d, ]+)", text)
    if str(game["steam_app_id"]) not in ids + [number for row in rows for number in re.findall(r"\d+", row)]:
        return None, "its PCGamingWiki page doesn't name this Steam app"
    link = f"{link}?oldid={answer['parse']['revid']}"
    apis = {label: field(text, name) for label, name in (("Direct3D", "direct3d versions"), ("DirectDraw", "directdraw versions"), ("OpenGL", "opengl versions"),
                                                        ("Vulkan", "vulkan versions"), ("Glide", "glide versions"), ("software", "software mode"))}
    apis = {label: value for label, value in apis.items() if value and value.lower() not in ("false", "unknown", "n/a")}
    bits = [label for label, name in (("32-bit", "windows 32-bit exe"), ("64-bit", "windows 64-bit exe")) if field(text, name).lower() == "true"]
    engines = [re.sub(r"\|.*", "", name).strip() for name in re.findall(r"\{\{Infobox game/row/engine\s*\|\s*([^}]*)\}\}", text)]
    row = re.search(r"\{\{Availability/row\s*\|\s*Steam\s*\|[^\n]*", text)
    drm = re.sub(r"<ref.*?(/>|</ref>)", "", row.group(0)).split("|", 3)[-1] if row else ""
    clients = [name for name in ("Ubisoft Connect", "Uplay", "EA app", "Origin", "Rockstar Games Launcher", "Bethesda.net", "Epic Games", "Denuvo", "Games for Windows - LIVE", "SecuROM")
               if name.lower() in drm.lower()]
    anti = field(text, "anticheat")
    return {
        "graphics_api": fact(apis, link) if apis else unknown(), "windows_executables": fact(bits, link) if bits else unknown(),
        "engine": fact(list(dict.fromkeys(engines)), link) if engines else unknown(), "controller": fact(field(text, "controller support"), link) if field(text, "controller support") else unknown(),
        "launcher_or_drm": fact(clients, link) if clients else unknown("the page's Steam row names none"),
        "anti_cheat_on_wiki": fact(anti, link) if anti else unknown(),
    }, None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cache", type=Path, required=True, help="a folder for the answers, outside the repository")
    cache = parser.parse_args().cache
    cache.mkdir(parents=True, exist_ok=True)
    listed = fetch(ANTI_CHEAT, cache, "anticheat.json", 0)
    games, problems = [], []
    for game in json.loads((HERE / "seed.json").read_text())["games"]:
        number, link = game["steam_app_id"], f"https://store.steampowered.com/app/{game['steam_app_id']}/"
        entry = {"steam_app_id": number, "why": game["why"]}
        try:
            entry.update(steam_facts(game, fetch(STEAM.format(number), cache, f"steam-{number}.json", 1.6), link))
            page = "https://www.pcgamingwiki.com/wiki/" + urllib.parse.quote(game["page"].replace(" ", "_"))
            facts, problem = wiki_facts(game, fetch(WIKI.format(urllib.parse.quote(game["page"])), cache, f"wiki-{number}.json", 1.0), page)
        except (urllib.error.URLError, KeyError, ValueError) as error:
            facts, problem = None, f"{type(error).__name__}: {error}"
        if facts:
            entry.update(facts)
        else:
            problems.append(f"{number} {game['page']}: {problem}")
            entry["wiki_problem"] = problem
        entry["anti_cheat"] = listed_anti_cheat(listed, number, [game["page"], (entry.get("name") or {}).get("value")])
        entry.setdefault("name", unknown(game["page"]))
        games.append(entry)
        print(f"{number:>8} {entry['name'].get('value') or game['page']}", file=sys.stderr)
    (HERE / "games.json").write_text(json.dumps({"fetched": datetime.date.today().isoformat(), "games": games}, indent=1, ensure_ascii=False) + "\n")
    print("\n".join(problems) or "every page matched its Steam app", file=sys.stderr)


if __name__ == "__main__":
    main()
