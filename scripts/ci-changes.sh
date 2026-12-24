#!/bin/sh
# CI (pr.yml, macos.yml): what a pull request's changed files need besides the tests, as lines for $GITHUB_OUTPUT.
#   app=true      a file that can break the shipped build, its installers or the real models: app.yml runs before the
#                 merge. Otherwise dev.yml builds and packages the same on main, before any tag
#   docker=true   anything but docs/ and .github/ (docker.yml itself counts)
#   sh scripts/ci-changes.sh BASE HEAD      a pull request's merge commit, checked out two deep: HEAD^1 HEAD
set -eu
app=false docker=false
files=$(git -c core.quotePath=false diff --name-only --no-renames "$1" "$2")  # no renames: a moved file counts under both names
while IFS= read -r f; do
  case "$f" in
    Cargo.toml|Cargo.lock|*/Cargo.toml|*/build.rs|packaging/*|crates/starter/*|crates/nets/*) app=true ;;
    crates/app/src/tflib.rs|crates/library/src/model_files.rs) app=true ;;  # TensorFlow's and the models' downloads
    scripts/app-build.sh|scripts/dsp-rust-mac.sh|scripts/tf-check.sh|scripts/package.sh) app=true ;;
    .github/workflows/app.yml|.github/workflows/pr.yml|.github/workflows/macos.yml|scripts/ci-changes.sh) app=true ;;
  esac
  case "$f" in
    .github/workflows/docker.yml) docker=true ;;
    ''|docs/*|.github/*) ;;
    *) docker=true ;;
  esac
done <<LIST
$files
LIST
echo "app=$app"
echo "docker=$docker"
