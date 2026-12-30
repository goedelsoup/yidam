"""Reproduce the one-sided audit test from aggregate counts only."""
import argparse
from math import comb

# (usual errors, usual readable, prompt errors, prompt readable)
A = (5, 40, 1, 37)
B = (4, 39, 2, 39)


def greater(usual, n, prompt, m):
    """Probability of at least this many prompt errors given the margins."""
    if not (0 <= usual <= n and 0 <= prompt <= m and n and m):
        raise ValueError("each arm needs 0 <= errors <= readable and readable > 0")
    errors = usual + prompt
    return sum(comb(m, i) * comb(n, errors - i)
               for i in range(prompt, min(m, errors) + 1)) / comb(n + m, errors)


def pool(*rows):
    for row in rows:
        greater(*row)
    return tuple(map(sum, zip(*rows)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--c", nargs=4, type=int, metavar=("USUAL_ERR", "USUAL_N", "PROMPT_ERR", "PROMPT_N"))
    args = parser.parse_args()
    rows = {"A": A, "B": B, "A+B": pool(A, B)}
    if args.c:
        if max(args.c[1::2]) > 40:
            parser.error("the pilot samples at most 40 per arm")
        try:
            rows["A+B+C"] = pool(A, B, args.c)
        except ValueError as exc:
            parser.error(str(exc))
    for label, row in rows.items():
        u, n, p, m = row
        print(f"{label}: usual {u}/{n}, prompt {p}/{m}, one-sided p={greater(*row):.4f}")
