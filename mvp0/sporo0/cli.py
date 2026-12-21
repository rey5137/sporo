"""The `sporo0` command: `inputs` (D-49) and `run` (R-M0-06, R-M0-08, R-M0-11, R-M0-13, R-M0-17)."""

import argparse
from pathlib import Path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="sporo0")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("inputs", help="regenerate the fixed input sets")
    run = commands.add_parser("run", help="search the train set in fast mode")
    run.add_argument("--setup", type=Path, default=Path("examples/cardgame.toml"))
    run.add_argument("--workers", type=int)
    run.add_argument("--seasons", type=int)
    run.add_argument("--population", type=int)
    why = commands.add_parser("why", help="explain gene changes")
    why.add_argument("path", type=Path)
    diff = commands.add_parser("diff", help="compare train results")
    diff.add_argument("left", type=Path)
    diff.add_argument("right", type=Path)
    args = parser.parse_args(argv)
    if args.command == "inputs":
        from .generate import regenerate

        regenerate(Path("data"))
        return 0

    from . import fossil

    if args.command in ("why", "diff"):
        from . import explain

        try:
            if args.command == "why":
                print(explain.why(fossil.read(args.path)))
            else:
                print(explain.diff(fossil.read(args.left), fossil.read(args.right)))
        except (ValueError, OSError) as error:
            parser.error(str(error))
        return 0

    from .promotion import promote_logged
    from .search import run_search, save_archive

    try:
        result = run_search(args.setup, args.workers, args.seasons, args.population)
        path = save_archive(result)
        logged = promote_logged(result, args.workers)
        test = logged.result
        if test.verdict == "pass":
            published = fossil.publish(fossil.from_run(result, logged.row))
    except (ValueError, OSError) as error:
        parser.error(str(error))
    winner = result.proposal.evaluation
    print(f"Proposal {winner.digest.hex()}  train score {winner.overall.value.hex()}")
    print(path)
    if test.verdict == "pass":
        print(f"Promotion passed. Result recorded in fossils/promotion_tests.toml. Fossil: {published}")
    else:
        print(f"Promotion failed ({test.verdict}). Result recorded in fossils/promotion_tests.toml. No fossil written.")
    return 0
