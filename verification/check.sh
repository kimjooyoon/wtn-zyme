set -eu
lean +leanprover/lean4:v4.34.1 -DwarningAsError=true verification/Bounds.lean
python3 -B verification/ledger.py
