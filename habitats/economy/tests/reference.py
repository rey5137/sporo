"""The same rules second by second, written on their own from RFC 0002 §10 to check `economy.py`. Tests only."""

import json
from pathlib import Path

from sporo_sim import Rng

TABLE = json.loads(Path(__file__).parents[1].joinpath("numbers.json").read_text(encoding="utf-8"))
MULTIPLIERS = [250, 287, 330, 379, 435, 500, 574, 660, 758, 871, 1000]
MULTIPLIERS += [1149, 1320, 1516, 1741, 2000, 2297, 2639, 3031, 3482, 4000]


class Item:
    def __init__(self, kind, tier, position, cost, growth=None, power=0, upgrade=None):
        self.kind, self.tier, self.position = kind, tier, position
        self.cost, self.growth, self.power, self.upgrade = cost, growth, power, upgrade
        self.count, self.seen_at, self.first = 0, None, None


class Game:
    def __init__(self, tuned, player):
        def tiers(kind, power, cost_gene, power_gene):
            for tier, row in enumerate(TABLE[kind], 1):
                genes = tuned.get(kind, {}).get(str(tier), {})
                cost = row["cost"] * MULTIPLIERS[genes.get(cost_gene, 10)]
                yield Item(kind, tier, tier, cost, row["growth"], row[power] * MULTIPLIERS[genes.get(power_gene, 10)])

        self.research = list(tiers("research", "reputation", "price_step", "reputation_step"))
        self.workers = list(tiers("workers", "rate", "cost_step", "rate_step"))
        self.upgrades = [
            Item("upgrades", n, 8 + n, u["cost"] * 1000, upgrade=u) for n, u in enumerate(TABLE["upgrades"], 1)
        ]
        self.tables = {"research": self.research, "workers": self.workers, "upgrades": self.upgrades}
        self.player = player
        self.money = self.data = self.reputation = 0
        self.per_click = 1000
        self.now = 0

    def available(self, item):
        if item.kind != "upgrades":
            return True
        if item.count:
            return False
        return all(self.tables[kind][tier - 1].count >= n for kind, tier, n in item.upgrade["needs"])

    def look(self):
        for items, purse in ((self.research, self.data), (self.workers, self.money), (self.upgrades, self.money)):
            for item in items:
                if item.seen_at is None and purse * 2 >= item.cost and self.available(item):
                    item.seen_at = self.now

    def gain(self, item):
        if item.kind != "upgrades":
            return item.power * 10
        clicks_gain = worker_gain = 0
        for target in item.upgrade["raises"]:
            old = self.per_click if target[0] == "click" else self.tables[target[0]][target[1] - 1].power
            more = old * item.upgrade["factor"] + item.upgrade["add"] * 1000 - old
            if target[0] == "click":
                clicks_gain += more * self.player["clicks"]
            if target[0] == "workers":
                worker_gain += more * self.workers[target[1] - 1].count * 10
        return clicks_gain + worker_gain

    def pick(self, items, purse):
        items = [item for item in items if item.seen_at is not None and self.available(item)]
        if self.player["type"] != "planner":
            items = [item for item in items if item.cost <= purse]
            return sorted(items, key=lambda item: (item.seen_at, item.position))[-1] if items else None
        early = [
            item
            for item in items
            if item.upgrade and {t[0] for t in item.upgrade["raises"]} == {"research"} and item.cost <= purse
        ]
        if early:
            return sorted(early, key=lambda item: (item.cost, item.position))[0]
        chosen, most = None, 0
        for item in sorted(items, key=lambda item: (item.cost, item.position)):
            gain = self.gain(item)
            if gain > 0 and (chosen is None or gain * chosen.cost > most * item.cost):
                chosen, most = item, gain
        return chosen if chosen and chosen.cost <= purse else None

    def grow(self, item):
        item.count += 1
        if item.count == 1:
            item.first = self.now
        if item.growth:
            item.cost = item.cost * item.growth // 1000 // 1000 * 1000

    def shop(self):
        """At most one research, then at most one good. The player looks again after each."""
        research = self.pick(self.research, self.data)
        if research:
            self.data -= research.cost
            self.reputation += research.power
            self.grow(research)
            self.look()
        good = self.pick(self.workers + self.upgrades, self.money)
        if good:
            self.money -= good.cost
            self.grow(good)
            if good.upgrade:
                for target in good.upgrade["raises"]:
                    factor, add = good.upgrade["factor"], good.upgrade["add"] * 1000
                    if target[0] == "click":
                        self.per_click = self.per_click * factor + add
                    else:
                        item = self.tables[target[0]][target[1] - 1]
                        item.power = item.power * factor + add
            self.look()
        return research or good


def play(tuned, player, seed):
    game = Game(tuned, player)
    rng = Rng(seed)
    days = [player["minutes"] * 60 * (80 + rng.below(41)) // 100 for _ in range(2)]
    attended = 0
    for day in days:
        for moment in range(day):
            game.now += 1
            game.money += 5 * game.reputation
            for worker in game.workers:
                if worker.count:
                    game.data += worker.count * worker.power
            here = player["type"] != "idler" or moment % (player["interval"] * 60) < 60
            if here:
                attended += 1
                if attended % 10 == 0:
                    game.data += player["clicks"] * game.per_click
            game.look()
            while here and game.shop():
                pass
    return {
        "open": sum(days),
        "unlocks": [item.first for item in game.research + game.workers],
        "money": game.money,
        "data": game.data,
        "levels": [item.count for item in game.research],
        "hired": [item.count for item in game.workers],
        "used": [item.count for item in game.upgrades],
    }
