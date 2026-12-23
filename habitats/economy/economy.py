"""One player's two days in the economy, jumping from event to event (R-M1-06, RFC 0002 §10).

All amounts are integers in thousandths. `tests/reference.py` plays the same rules second by second.
"""

from collections.abc import Iterator

from published import PUBLISHED, start_values
from sporo_sim import Rng

DAYS = 2  # the published numbers would otherwise leave little to unlock (D-88)
WATCH = 60  # seconds an idler attends at the start of each interval
UNIT = 1000
NEVER = 1 << 62
WORKERS = len(PUBLISHED["workers"])
UPGRADES = PUBLISHED["upgrades"]
GROWTH = {table: [row["growth"] for row in PUBLISHED[table]] for table in ("workers", "research")}
# Upgrades that raise nothing but the reputation of later research.
FOR_RESEARCH = [all(target[0] == "research" for target in upgrade["raises"]) for upgrade in UPGRADES]
UNLOCKS_BY = {}  # what is bought -> the upgrades that require it
for index, upgrade in enumerate(UPGRADES):
    for table, tier, _ in upgrade["needs"]:
        UNLOCKS_BY.setdefault((table, tier), []).append(index)


def open_seconds(minutes: int, seed: int) -> list[int]:
    """One draw a day, always all of them, so that both sides of a pair share their luck."""
    rng = Rng(seed)
    return [minutes * 60 * (80 + rng.below(41)) // 100 for _ in range(DAYS)]


def spells(days: list[int], interval: int) -> Iterator[tuple[int, bool]]:
    """The open time as (seconds, attended). Only an idler has an interval, in minutes."""
    for left in days:
        while interval and left:
            watched = min(left, WATCH)
            yield watched, True
            away = min(left - watched, interval * 60 - WATCH)
            if away:
                yield away, False
            left -= watched + away
        if left:
            yield left, True


def seconds_to(need: int, rate: int, clicked: int, phase: int) -> int:
    """The first second by which `need` has arrived, at `rate` a second plus `clicked` at every 10th attended second,
    of which `phase` have passed. At least 1, because a player acts at the end of a second."""
    if need <= 0:
        return 1
    ten = 10 * rate + clicked
    if not ten:
        return NEVER
    tens, need = divmod(need - 1, ten)
    need += 1
    click_at = 10 - phase
    if rate:
        wait = -(-need // rate)
        if wait >= click_at:
            wait = max(click_at, -((clicked - need) // rate))
    else:
        wait = click_at
    return 10 * tens + wait


def best(offers: list[tuple[int, int, int]]) -> int | None:
    """The position with the highest gain per cost among (gain, cost, position). Ties go to the cheaper, then the
    lower position. Zero gain is never bought."""
    top = None
    for offer in offers:
        gain, cost, position = offer
        if not gain:
            continue
        if top is None:
            top = offer
            continue
        ahead = gain * top[1] - top[0] * cost
        if ahead > 0 or (ahead == 0 and (cost, position) < top[1:]):
            top = offer
    return top and top[2]


def newest(seen: dict[int, int], costs: list[int], purse: int) -> int | None:
    """The affordable item seen most recently. Ties go to the higher published position."""
    return max((item for item in seen if costs[item] <= purse), key=lambda item: (seen[item], item), default=None)


def cheapest(offers: list[tuple[int, int]], purse: int) -> int | None:
    """The position of the cheapest affordable item among (cost, position). Ties go to the lower position."""
    return min((offer for offer in offers if offer[0] <= purse), default=(0, None))[1]


def grown(cost: int, growth: int) -> int:
    """The price after a purchase, floored to a whole unit as in the game. `growth` is in permille."""
    return cost * growth // (UNIT * UNIT) * UNIT


def play(tuned: dict, player: dict, seed: int) -> dict:
    """The whole final state. Goods are the workers, then the upgrades, in published order."""
    planner = player["type"] == "planner"
    clicks = player["clicks"]
    prices = start_values(tuned, "research", "cost")
    reputations = start_values(tuned, "research", "reputation")
    costs = start_values(tuned, "workers", "cost") + [upgrade["cost"] * UNIT for upgrade in UPGRADES]
    rates = start_values(tuned, "workers", "rate")
    levels = [0] * len(prices)
    hired = [0] * WORKERS
    used = [0] * len(UPGRADES)
    owned = {"research": levels, "workers": hired, "upgrades": used}
    per_click = PUBLISHED["data_per_click"] * UNIT
    money = data = reputation = income = second = attended = 0
    unlocks = [None] * (len(prices) + WORKERS)
    # Items that half their cost would show, and the second at which each other item was first seen.
    hidden_research = list(range(len(prices)))
    hidden_goods = [*range(WORKERS), *(WORKERS + i for i, upgrade in enumerate(UPGRADES) if not upgrade["needs"])]
    seen_research, seen_goods = {}, {}

    def meets(index):
        return all(owned[table][tier - 1] >= count for table, tier, count in UPGRADES[index]["needs"])

    def look():
        """An item is seen for good once its owner holds half its cost."""
        for hidden, seen, cost, purse in (
            (hidden_research, seen_research, prices, data),
            (hidden_goods, seen_goods, costs, money),
        ):
            for item in [i for i in hidden if 2 * purse >= cost[i]]:
                hidden.remove(item)
                seen[item] = second

    def bought(table, tier):
        """Upgrades whose last need this purchase meets can be seen at once."""
        for index in UNLOCKS_BY.get((table, tier + 1), ()):
            good = WORKERS + index
            if not used[index] and good not in seen_goods and good not in hidden_goods and meets(index):
                hidden_goods.append(good)
        look()

    def gain(good):
        """Added data per 10 seconds."""
        if good < WORKERS:
            return 10 * rates[good]
        upgrade, added = UPGRADES[good - WORKERS], 0
        for target in upgrade["raises"]:
            if target[0] == "click":
                added += clicks * (per_click * (upgrade["factor"] - 1) + upgrade["add"] * UNIT)
            elif target[0] == "workers":
                tier = target[1] - 1
                added += 10 * hired[tier] * (rates[tier] * (upgrade["factor"] - 1) + upgrade["add"] * UNIT)
        return added

    def for_research():
        return [(costs[i], i) for i in seen_goods if i >= WORKERS and FOR_RESEARCH[i - WORKERS]]

    # What to buy next, or None. The planner may name an item that it still has to wait for.
    def next_research():
        if planner:
            return best([(reputations[i], prices[i], i) for i in seen_research])
        return newest(seen_research, prices, data)

    def next_good():
        if not planner:
            return newest(seen_goods, costs, money)
        item = cheapest(for_research(), money)
        return best([(gain(i), costs[i], i) for i in seen_goods]) if item is None else item

    def buy_research():
        nonlocal data, reputation
        item = next_research()
        if item is None or prices[item] > data:
            return False
        data -= prices[item]
        reputation += reputations[item]
        prices[item] = grown(prices[item], GROWTH["research"][item])
        levels[item] += 1
        if levels[item] == 1:
            unlocks[item] = second
        bought("research", item)
        return True

    def buy_good():
        nonlocal money, income, per_click
        good = next_good()
        if good is None or costs[good] > money:
            return False
        money -= costs[good]
        if good < WORKERS:
            costs[good] = grown(costs[good], GROWTH["workers"][good])
            hired[good] += 1
            if hired[good] == 1:
                unlocks[len(prices) + good] = second
            table, tier = "workers", good
        else:
            table, tier = "upgrades", good - WORKERS
            upgrade = UPGRADES[tier]
            used[tier] = 1
            del seen_goods[good]
            for target in upgrade["raises"]:
                if target[0] == "click":
                    per_click = per_click * upgrade["factor"] + upgrade["add"] * UNIT
                else:
                    values = rates if target[0] == "workers" else reputations
                    values[target[1] - 1] = values[target[1] - 1] * upgrade["factor"] + upgrade["add"] * UNIT
        income = sum(n * rate for n, rate in zip(hired, rates, strict=True))
        bought(table, tier)
        return True

    def goals(watched):
        """The least data and the least money at which something happens."""
        of_data = [(prices[i] + 1) // 2 for i in hidden_research]
        of_money = [(costs[i] + 1) // 2 for i in hidden_goods]
        if watched and planner:
            item, good = next_research(), next_good()
            of_data += [] if item is None else [prices[item]]
            of_money += [] if good is None else [costs[good]]
            of_money += [cost for cost, _ in for_research()]
        elif watched:
            of_data += [prices[i] for i in seen_research]
            of_money += [costs[i] for i in seen_goods]
        return min(of_data, default=NEVER), min(of_money, default=NEVER)

    days = open_seconds(player["minutes"], seed)
    for left, watched in spells(days, player["interval"]):
        while left:
            grant = PUBLISHED["money_per_reputation"] * reputation
            clicked = clicks * per_click if watched else 0
            phase = attended % 10
            data_goal, money_goal = goals(watched)
            wait = min(
                seconds_to(data_goal - data, income, clicked, phase), seconds_to(money_goal - money, grant, 0, 0)
            )
            step = min(wait, left)
            left -= step
            second += step
            money += grant * step
            data += income * step + clicked * ((phase + step) // 10)
            if watched:
                attended += step
            if wait > step:
                continue
            look()
            # One research and one good each pass. Both are tried, so no short cut.
            while watched and buy_research() | buy_good():
                pass
    return {
        "open": second,
        "unlocks": unlocks,
        "money": money,
        "data": data,
        "levels": levels,
        "hired": hired,
        "used": used,
    }
