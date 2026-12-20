"""Seasons, breed and mutate, with one pyribs archive per niche.

`season_seed = hash(project_seed, season_no)`; every random choice comes from a stream made from the season seed, the
niche and the child number (MVP 0 steps 5 and 6). The search reads only `data/train/`.
"""
