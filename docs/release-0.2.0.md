# Release 0.2.0: evidence

## The old repository name

The repository was called `trendsetter-axi` until 2026-12-27 (#39). Checked on 2026-12-28, with
no change made on GitHub:

| | Old | Canonical |
|---|---|---|
| URL | `https://github.com/papayuh/trendsetter-axi` | `https://github.com/papayuh/trendsetter-cli` |
| Browser | one redirect to the canonical page, 200 | 200 |
| Default branch | `main` | `main` |
| `git ls-remote ... HEAD` | `81e39bb` | `81e39bb` |
| Clean clone | `81e39bb`, with the current `README.md` | the same commit |

GitHub makes this redirect by itself for a renamed repository. It ends if a new repository takes
the old name, so do not reuse that name.

Not settled:

- Which URL the Hermes session opened. No transcript was found, so it is not known to be the one
  above. A checkout made in October stays as it was until someone pulls: no redirect reaches it.
- The replay with a fresh agent from the old name, to be run after the new `README.md` is on `main`.

## The top of README.md

Install and a first chart stand before the first picture. `trend/tests/docs.rs` holds that, and
that `plugin/skills/trend/SKILL.md` never again asks for a chart to be pasted.
