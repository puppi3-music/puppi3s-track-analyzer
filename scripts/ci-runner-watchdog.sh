#!/bin/sh
# CI (macos-tests.yml, macos-app.yml): cancels this run when one of its macOS jobs has waited MINUTES for a runner.
# GitHub keeps a job queued for 15 minutes before giving up ("not acquired by Runner"), can't cancel one job, and
# timeout-minutes counts only once a job runs; so the macOS jobs have workflows of their own, which this cancels
# whole, and retry.yml starts them again once (it looks for the warning below).
#   sh scripts/ci-runner-watchdog.sh MINUTES      (GH_TOKEN, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_RUN_ATTEMPT set)
set -eu
minutes=$1
api="repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/attempts/$GITHUB_RUN_ATTEMPT/jobs?per_page=100"
start=$(date +%s)
while :; do
  # the macOS jobs: name, status (queued until a runner takes it)
  jobs=$(gh api "$api" --jq '.jobs[] | select(.name | test("macos")) | "\(.status)\t\(.name)"') || jobs=
  waiting=$(printf '%s\n' "$jobs" | awk -F'\t' '$1 == "queued" || $1 == "waiting" || $1 == "pending" {print $2}')
  el=$(( $(date +%s) - start ))
  if [ -n "$jobs" ] && [ -z "$waiting" ]; then
    echo "every macOS job has a runner after $((el / 60)) min $((el % 60)) s"
    exit 0
  fi
  if [ $el -ge $((minutes * 60)) ]; then
    # retry.yml looks for these words
    echo "::warning::no macOS runner within $minutes minutes for: $(printf '%s' "$waiting" | tr '\n' ';'): cancelling this run, retry.yml starts it again"
    sleep 5  # the warning stored before the run (this job too) is cancelled
    gh run cancel "$GITHUB_RUN_ID" --repo "$GITHUB_REPOSITORY"
    sleep 60
    exit 1  # never "success": retry.yml reads the warning off a failed or cancelled job
  fi
  sleep 20
done
