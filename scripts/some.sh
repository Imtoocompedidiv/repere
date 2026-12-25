#!/bin/sh
# Index nine codes out of the seventy-odd, which is enough for most tests and quick everywhere.
#
#   scripts/some.sh [the repere program]
#
# Reads data/corpus.jsonl.gz, writes data/some.jsonl and data/some/.
set -e
repere=${1:-data/repere}
chmod +x "$repere"
rm -rf data/some
# Civil, commerce, justice administrative, consommation, route, procédure civile, sport, tourisme, pénal.
"$repere" snapshot data/corpus.jsonl.gz data/some.jsonl LEGITEXT000006070721 LEGITEXT000005634379 LEGITEXT000006070933 \
  LEGITEXT000006069565 LEGITEXT000006074228 LEGITEXT000006070716 LEGITEXT000006071318 LEGITEXT000006070719 LEGITEXT000006074073
"$repere" index data/some.jsonl data/some
