set -eu
umask 077
unset GH_TOKEN GITHUB_TOKEN
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUST_TEST_THREADS=1
export ELAN_TOOLCHAIN=leanprover/lean4:v4.34.1
cargo test --quiet --locked --example blood
BLOOD_FETCH=1 sh ci/blood/check.sh all
