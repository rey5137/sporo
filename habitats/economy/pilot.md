# The economy pilot (RFC 0002 §10, D-88)

`python3 -I habitats/economy/pilot.py all --workers 4`, Python 3.12.10 on macOS arm64, a busy machine. Train and tuning
sets from seed 1. Only the lines on time change between runs. "Bytes": `sporo habitat check` passes on the
900 tuning players on macOS arm64, and in CI on Linux x86_64 and arm64. The pinned hash below holds there too. `random`
has not run.

```text
[time]
CPU seconds for 3000 players on one worker: 8.85, 9.44, 8.95. Load average 41, 42, 52.
info: search of 6000 candidates on 1000 train players per type: 14.8 CPU hours
info: search of 6000 candidates on 500 train players per type: 7.4 CPU hours
info: the search figure leaves out the engine's own work, and assumes that no candidate is refused or reused
[reach]
Median first unlocks of 19: clicker 9, idler 19, planner 19
Tuning players that reach research 1 to 11: 100% 100% 100% 100% 83% 67% 66% 66% 65% 65% 64%
Tuning players that reach workers 1 to 8: 100% 100% 100% 100% 84% 66% 66% 66%
Tiers under 10%: none
[bytes]
SHA-256 of the results of 300 tuning players at the baseline:
  eb987c1743cd10d1686e6eb72f3360c8cf6cf102b53dabb4705995e532d0068a
info: tests/test_pilot.py pins it, so CI compares Linux and macOS
[heuristic]
Shifts: cost_step +10, rate_step +0, price_step +0, reputation_step +0
Genome: cost_step.1=20, cost_step.2=20, cost_step.3=20, cost_step.4=20, cost_step.5=20, cost_step.6=20,
  cost_step.7=20, cost_step.8=20
Tuning score 0.0823 after 41 evaluations with the baseline, 0 refused by a gate
info: longest_wait_share 496.3 -> 330.6
info: unlocks_missed 3.412 -> 3.989
info: changes_from_published 0 -> 8
[noise]
5 draws, refused 0 (none)
score -0.0260 sigma 0.096: price_step.4=5, reputation_step.3=12, reputation_step.10=7
score -0.0316 sigma 0.079: cost_step.8=1, price_step.2=1, price_step.6=19, reputation_step.5=9
score -0.0340 sigma 0.071: cost_step.4=4, cost_step.8=17, price_step.5=11, price_step.6=0, reputation_step.7=9,
  reputation_step.8=2
score -0.0056 sigma 0.042: rate_step.1=9
score -0.0312 sigma 0.092: rate_step.5=8, price_step.4=3, price_step.5=16, reputation_step.9=19
info: sigma 0.0793, delta 0.0540
info: the promotion set holds 3000 players
[fit]
30 draws, refused 0 (none). The gates are those on the full train set.
train/tuning: -0.026/-0.030 -0.032/-0.034 -0.034/-0.036 -0.006/-0.006 -0.031/-0.038 -0.046/-0.056 +0.004/-0.001
  +0.010/+0.007 -0.005/-0.005 -0.046/-0.049 -0.027/-0.031 -0.021/-0.022 -0.069/-0.071 -0.009/-0.017 -0.037/-0.042
  -0.080/-0.077 -0.048/-0.053 -0.018/-0.018 -0.004/-0.007 -0.093/-0.099 -0.040/-0.040 -0.001/-0.002 -0.024/-0.028
  -0.012/-0.013 -0.046/-0.045 -0.016/-0.017 +0.006/+0.006 -0.034/-0.034 -0.059/-0.065 -0.006/-0.008
1000 train players per type: correlation 0.9943
info: 500 train players per type: correlation 0.9915
[gate]
lowest_type_share_with_5_unlocks at least 0.9: the baseline has 1.0000 (standard error 0.0000)
67 draws, refused 2 (in_tier_order 2), passed without a gain 55
score +0.0043 value 1.0000 standard error 0.0000 clear: price_step.1=7, price_step.7=11, reputation_step.4=19,
  reputation_step.8=16
score +0.0103 value 1.0000 standard error 0.0000 clear: cost_step.5=6, rate_step.5=12, reputation_step.7=6,
  reputation_step.9=6, reputation_step.11=5
score +0.0063 value 1.0000 standard error 0.0000 clear: rate_step.6=4
score +0.0581 value 1.0000 standard error 0.0000 clear: cost_step.7=20, price_step.4=0, price_step.7=12,
  reputation_step.4=19
score +0.0386 value 1.0000 standard error 0.0000 clear: cost_step.4=11, cost_step.5=0, rate_step.1=14, rate_step.6=6,
  reputation_step.2=9, reputation_step.11=11
score +0.0239 value 1.0000 standard error 0.0000 clear: cost_step.4=8, price_step.4=15, price_step.11=17
score +0.1158 value 1.0000 standard error 0.0000 clear: cost_step.4=18, cost_step.8=19
score +0.0047 value 1.0000 standard error 0.0000 clear: cost_step.4=15, cost_step.7=14, rate_step.3=19,
  price_step.5=6, price_step.8=17
score +0.0350 value 1.0000 standard error 0.0000 clear: cost_step.5=6, rate_step.2=12
score +0.0174 value 1.0000 standard error 0.0000 clear: cost_step.2=5, price_step.4=15
```

| Row of §10 | Result | Numbers | If not |
|---|---|---|---|
| Time | pass | 8.85 s, the least of 3 |  |
| Reach | pass | median clicker 47% of the unlocks (40% to 60% passes), 0 tiers under 10% |  |
| Headroom | pass | 0.0823 on tuning |  |
| Fit | pass | 0.9943 on 1000 per type, 0.9915 on 500 |  |
| Gate | pass | baseline 1.0000, needs 0.95; 0 of 10 genomes within 2 standard errors |  |
| Bytes | pass | the same on macOS arm64 and Linux x86_64 |  |
