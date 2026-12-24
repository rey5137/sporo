# 13 — Examples

**Covers:** game-balance words in Sporo words, setup files for four kinds of game problem, shorter sketches for the
other audiences, the organs each uses and the baseline it must beat, and delivery routing as the stretch test.
**Read when:** you need a realistic setup file, or a test habitat beyond card-game balance.
**Owns:** nothing. These are sketches, not setup files that the reader accepts; RFC 0004
[§9](../../../rfc/0004-language-level-1.md) says what their lines become. The rules are in `concept/11` and `concept/12`.

---

The order follows `SPEC.md` §0: games first (§2 to §5), then code evolution (§6), settings (§7), apps built on
Sporo (§8) and the stretch test (§9). Every example needs a simulator the owner writes (`concept/10` §6).

## 1. Your game in Sporo words

| What a game designer says | Sporo word | Note |
|---|---|---|
| the numbers I may change (attack, cost, drop rate, price) | **genes**, in the `seed` | each with a range |
| the numbers shipped today, tuned by hand | **baseline** | the search must beat it (P-3) |
| my headless game with its bots | **simulator**, in the `habitat` | the owner's code (`concept/10` §6) |
| the decks, team comps or player types I test with | **saved inputs** | split into train and promotion sets (INV-2) |
| play styles, archetypes, classes | **niches** | the search keeps a best answer for each |
| "every deck near 50%", "level 10 in about 8 hours" | `less` and `more` lines in **`thrive`** | each names a measure |
| "no card may cost 0", "no infinite combo" | `must` lines in **`thrive`** | gates: fail one and the candidate is out (INV-3) |
| one batch of seeded bot runs | a **season** | |
| the balance patch I ship | a **fossil** | replays byte for byte from its genes, seed and inputs |
| the patch notes | `sporo diff` and `sporo why` | what changed and where it came from (P-6) |
| "the dragon deck wins too often" | a **`pain`** | becomes a test (MVP 2) |
| the last check before a patch ships | the **promotion test** | on inputs the search never saw |

### Which organs for which problem

| Problem | Audience (`SPEC.md` §0) | Main organs | Ordinary way to beat | First MVP |
|---|---|---|---|---|
| Card-game balance (§2) | 1 | `thrive`, `breed`, `niches` | designers tuning numbers by hand | MVP 0 (built in), MVP 1 |
| Roguelike deckbuilder (§3) | 1 | `thrive`, `breed`, `niches` | hand tuning from seeded bot runs | MVP 1 |
| Auto-battler (§4) | 1 | `thrive`, `breed`, `niches` | hand tuning between patches | MVP 1 |
| Game economy (§5) | 1 | `thrive`, `breed`, `niches` | a spreadsheet model | MVP 1 |
| Code evolution (§6) | 2 | `thrive`, `breed`, `pain`, a code gene | the hand-written function | MVP 2 |
| Speed tuning (§7) | 3 | `thrive`, `temperature` | default settings | Later (the search alone from MVP 1) |
| Apps built on Sporo (§8) | not a direct user | `pain`, `immune`, `metabolism`, `field`, `herd` | scripts, fixed lists, fixed rules | Later |
| Delivery routes (§9) | stretch test | `field`, `trail`, `herd` | a route solver such as OR-Tools | Later |

The game rows need `niches` in the engine that serves them; MVP 1 has the archive (D-19). Player complaints as
`pain` tests come in MVP 2.

## 2. Card-game balance (the MVP 0 demo)

A card game has 160 cards, and some decks always win. Sporo changes the creatures' numbers until every play style can
win. MVP 0 uses a real game, Legends of Code and Magic 1.2, and its published card values are the numbers to beat
(D-30). The file MVP 0 reads is the TOML of `concept/12` §3; this is the same setup in the language to come.

```
habitat CardGame
  input decks: list of Deck
  simulate 3,480 bot matches per season

seed Cards
  gene cost of each creature from 0 to 12
  gene attack of each creature from 0 to 12
  gene defense of each creature from 1 to 12

thrive
  must change at most 40 cards
  less distance from a 50% win rate, for every deck
  more decks that people play
  less changes from the current cards   # players hate big changes

breed
  parents top 20% per niche
  mix genes from 2 parents
  mutate 1% of genes                    # small steps, few surprises

niches by play_style                    # fast, slow, combo
pain "The dragon deck wins too often."
fossil Cards every patch, go live on owner yes
```

**Why these organs:** no ordinary solver knows what "fun" is. `niches` keeps fast, slow and combo decks alive, `pain`
turns player complaints into tests, and `breed` joins the card numbers of two good versions.

**What the owner codes:** bot matches between two decks, one bot per play style, and the three measures.

## 3. Roguelike deckbuilder

A solo deckbuilder has three archetypes. One of them clears the last boss far more often than the others. Today the
designer changes a number, starts about a hundred seeded bot runs by hand and reads the table.

```
habitat Deckbuilder
  input runs: list of RunSetup        # character, start relics, map
  simulate 2,000 bot runs per season

seed Numbers
  gene damage of each card from 1 to 30
  gene cost of each card from 0 to 3
  gene hp of each enemy from 10 to 300

thrive
  must end every run in 200 turns     # no endless combo
  less distance from a 30% clear rate, for every archetype
  more cards picked at least once
  less changes from the current numbers
  beat baseline current_patch

niches by archetype                   # strength, block, poison
fossil Numbers every patch, go live on owner yes
```

**What the owner codes:** a headless run (map, fights, card rewards) and one bot per archetype. The bots are the weak
point: a bot that drafts badly makes its archetype look weak.

## 4. Auto-battler

An auto-battler has 50 units and 8 traits. After each patch one team comp wins most lobbies.

```
habitat AutoBattler
  input lobbies: list of Lobby        # 8 team comps per lobby
  simulate 5,000 lobbies per season

seed Units
  gene attack of each unit from 10 to 200
  gene health of each unit from 100 to 2000
  gene cost of each unit from 1 to 5

thrive
  must keep every cost-1 unit weaker than every cost-5 unit
  less distance from an average place of 4.5, for every comp
  more comps with an average place under 4.8
  less changes from the current units
  beat baseline current_patch

niches by main_trait
fossil Units every patch, go live on owner yes
```

**What the owner codes:** the fight between two boards, and the list of comps to test. Fights have no player choices,
so this simulator is the cheapest of the four.

## 5. Game economy

MVP 1's own economy habitat simulates a published game instead (D-88, RFC 0002 §10). This section stays as an example.

A free game gives gold from fights and sells upgrades. Some players run out of gold at level 6; others have nothing
left to buy at level 20.

```
habitat Economy
  input players: list of PlayerType   # hours per day, skill, spends or not
  simulate 3,000 players for 30 days per season

seed Rates
  gene gold_drop of each stage from 5 to 500
  gene price of each upgrade from 10 to 10,000
  gene xp_needed of each level from 100 to 50,000

thrive
  must keep every price above the one before it
  must let every player type reach level 10
  less distance from 8 hours to level 10, for every player type
  less gold unspent at day 30
  less changes from the current rates
  beat baseline current_rates

niches by player_type                 # casual, daily, expert
fossil Rates every patch, go live on owner yes
```

**What the owner codes:** a model of one player's day (play, earn, buy) per player type. Here a season is a batch of
simulated months, not of matches (R-CORE-04).

## 6. Code evolution (audience 2, MVP 2)

A job scheduler has one hand-written rule for which job runs next. An AI writes other rules; Sporo keeps one only if
it wins through every gate and the held-out test.

```
habitat Scheduler
  input saved_jobs from last 30 days
  output run_order
  limit plan_time 50 ms

seed Policy
  gene queues from 1 to 4
  code gene pick_next                 # a helper slot the AI may fill (R-ARC-03)

thrive
  must run every job
  must give no job a wait over 10 minutes
  less average_wait
  less size
  beat baseline shortest_job_first

pain "Small jobs wait behind one huge job."
```

What Sporo adds here to the usual AI search loop: every AI answer is stored, so a season replays without the AI
(INV-6); the winner is tested on inputs the search never saw (INV-2); and nothing goes live without a yes (INV-4).

## 7. Speed tuning (audience 3, Later for its edge)

A web server has 30 settings that affect each other. Sporo searches for the fastest mix on a test server.

```
habitat ServerSpeed
  input saved_traffic from last 7 days
  simulate replay saved_traffic on a test server

seed Settings
  gene threads from 2 to 64
  gene cache_size from 64 MB to 4 GB
  gene compression from [off, fast, small]

thrive
  must give the same answers as today
  less response_time
  less memory
  beat baseline default_settings

temperature hot -> cold over 40 seasons
```

Ordinary tuners already search settings well. What Sporo adds is the safe road to production: gates, shadow, a signed
yes and rollback, all Later (R-RDM-04). Timings on a real server do not repeat exactly, so the measures need care
(P-4).

## 8. Apps built on Sporo (not direct users)

A café owner or a shop owner cannot write a simulator or a body template, so they never use Sporo itself (`SPEC.md`
§0). A developer builds an app for them on Sporo; that developer is the owner in the spec's sense. These sketches
show the organs such apps would use. All of them are Later.

**Data cleaning** (`pain`, `immune`, `sleep`). An app turns order sheets from 20 suppliers into clean orders. The
baseline is hand-written cleaning scripts.

```
habitat SupplierSheets
  input rows: list of Text
  output clean: list of Order
  examples 50 rows fixed by hand

thrive
  must match every hand-fixed example
  less rows rejected

immune
  on strange row -> quarantine, ask owner

pain "Row 52: 03/04 means 3 April, not 4 March."
```

**Pricing** (`niches`, `metabolism`). An app tries discount plans for a café on a copy of past sales, never on real
customers. The baseline is a fixed price list. The weak point is the simulator: past sales can mislead, so shadow
matters.

```
habitat Prices
  input past_sales, weather, time_of_day
  simulate sales from the last 90 days

seed Discounts
  gene happy_hour from [none, 14-16, 15-17]
  gene combo_discount from 0% to 20%

thrive
  must keep every price above cost
  more profit

niches by time_of_day
```

**Screen layout** (`grow`, `field`). An app grows a checkout screen for a small phone, a big phone and a tablet. The
baseline is one fixed design.

```
field placement
  pull pay_button toward the thumb area (strength 3)
  push anything that overlaps (strength 5)
  settle in 100 steps -> positions

niches by screen_size
```

**Server security** (`immune`, `herd`). Ten servers learn what a normal login looks like and warn each other. The
baseline is fixed firewall rules.

```
immune
  learn normal from last 14 seasons
  on strange login -> slow down, ask owner

herd across servers
  share rumor "this address is attacking"
  believe when 3 of 10 agree, one vote per server
```

## 9. Stretch test: delivery for a small shop

A delivery app built on Sporo plans routes for a small food shop with 3 drivers on motorbikes. It is easy to follow,
not one Sporo is best at: a route solver such as OR-Tools solves a job this small very well, so it is the named
baseline, and routing is a stretch test Sporo may lose (D-13, P-7). It is also the one example that uses nearly every
organ, most of them Later.

```
# One season = one day of saved orders.

habitat Delivery
  input orders: list of Order     # address, ready time, size
  input map: Map
  input drivers = 3
  output routes: list of Route
  limit plan_time 2 seconds
  simulate travel_time from saved trips
  keep saved days 14 seasons, addresses as map squares

seed Route
  gene start_with from [nearest, oldest, biggest]
  gene batch_size from 1 to 4
  gene follow_trails from 10% to 90%
  grow plan -> [batches, stop_order]

field batches
  particle order
  pull orders that are near (strength 2)
  pull orders ready at the same time (strength 1)
  push orders more than 3 km apart (strength 3)
  settle in 200 steps -> batches

trail street
  mark +1 when trip is fast
  fade 10% per season

thrive
  must deliver all orders
  less late_orders weight 10
  less minutes_driven
  less size
  population 20
  budget 2 cpu-hours per night
  beat baseline or_tools
  niches by district
  temperature hot -> cold over 30 seasons, per niche
  share energy equally between niches

immune
  learn normal from last 14 seasons
  on strange order -> quarantine, ask owner
  quarantine costs like 3 late orders
  on crash -> regrow from seed

herd across driver_phones
  share rumor "street blocked", "heavy rain"
  believe when 2 of 3 agree, one vote per person
  a rumor changes route weights by 20% at most

metabolism
  move to fossil bed after 30 seasons hungry, with owner yes

sleep at 02:00
  replay all saved days and all pain tests
  keep a simpler version only if every answer is the same

fossil best Route every morning at 06:00
  shadow 3 days next to the live fossil
  go live on owner yes
```

A day with this program: the live fossil plans from 06:00 and gives the same plan for the same input. Two driver
phones report a blocked street, and routes avoid it a little more. A strange order (200 cups, 40 km away) is put aside
for the owner. At night 20 route programs compete on the saved days, and none touches a real driver. A new fossil is
proposed in the morning, runs in shadow for 3 days inside the engine, and goes live only when the owner reads
`sporo diff` and signs a yes.
