"""Seasons, breed and mutate, with one pyribs archive per niche.

`season_seed = hash(project_seed, season_no)`; every random choice comes from a stream made from the season seed, the
niche and the child number (R-M0-06, R-DET-02). The search reads only `data/train/` (INV-2).
"""
