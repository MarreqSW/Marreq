#!/usr/bin/env bash
# Rehearse two immutable versions without contacting a real host.
set -Eeuo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")"/.. && pwd)"
work=$(mktemp -d)
trap 'find "$work" -depth -delete' EXIT
export REAL_GIT
REAL_GIT=$(command -v git)
upstream="$work/upstream"
product="$work/product"
export FIXTURE_UPSTREAM="$upstream"
export MARREQ_DEVOPS_STORE="$work/installed"
mkdir "$work/bin"
cat > "$work/bin/git" <<'MOCK'
#!/usr/bin/env bash
set -Eeuo pipefail
if [[ ${9:-} == fetch ]]; then
  [[ "$1" == -C && "$3" == -c && "$4" == protocol.allow=never &&
     "$6" == protocol.https.allow=always && "${8}" == http.sslVerify=true && "${13}" == origin ]]
  [[ ${FAIL_FETCH:-0} == 0 ]] || exit 46
  exec "$REAL_GIT" -C "$2" fetch --quiet --no-tags "$FIXTURE_UPSTREAM" "${@: -1}"
fi
exec "$REAL_GIT" "$@"
MOCK
chmod +x "$work/bin/git"
git clone --quiet --no-local "$root/devops" "$upstream"
git init --quiet "$product"
git -C "$product" remote add origin https://github.com/MarreqSW/Marreq.git
cp "$root/.gitmodules" "$product/.gitmodules"
git -C "$product" add .gitmodules
product_pin() {
  git -C "$product" update-index --add --cacheinfo "160000,$1,devops"
  git -C "$product" -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm pin
  git -C "$product" rev-parse HEAD
}
version_one=$(git -C "$upstream" rev-parse HEAD)
first=$(product_pin "$version_one")
git -C "$product" update-ref refs/remotes/origin/main "$first"
export PATH="$work/bin:$PATH"
if "$root/scripts/require-devops.sh" "$product"; then exit 1; fi
"$root/scripts/provision-devops.sh" "$product"
"$root/scripts/provision-devops.sh" "$product"
[[ "$("$root/scripts/require-devops.sh" "$product")" == "$MARREQ_DEVOPS_STORE/$version_one/scripts" ]]
printf '# alternate fixture version\n' >> "$upstream/README.md"
git -C "$upstream" add README.md
git -C "$upstream" -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm next
version_two=$(git -C "$upstream" rev-parse HEAD)
second=$(product_pin "$version_two")
if "$root/scripts/provision-devops.sh" "$product"; then exit 1; fi
git -C "$product" update-ref refs/remotes/origin/main "$second"
git -C "$product" checkout -q --detach "$first"
if FAIL_FETCH=1 "$root/scripts/provision-devops.sh" "$product" "$second"; then exit 1; fi
test ! -e "$MARREQ_DEVOPS_STORE/$version_two"
test -z "$(find "$MARREQ_DEVOPS_STORE" -name '.stage.*' -print -quit)"
[[ "$("$root/scripts/require-devops.sh" "$product")" == "$MARREQ_DEVOPS_STORE/$version_one/scripts" ]]
"$root/scripts/provision-devops.sh" "$product" "$second"
[[ "$("$root/scripts/require-devops.sh" "$product")" == "$MARREQ_DEVOPS_STORE/$version_one/scripts" ]]
git -C "$product" checkout -q --detach "$second"
[[ "$("$root/scripts/require-devops.sh" "$product")" == "$MARREQ_DEVOPS_STORE/$version_two/scripts" ]]
git -C "$MARREQ_DEVOPS_STORE/$version_two" remote set-url origin https://example.invalid/DevOps.git
if "$root/scripts/require-devops.sh" "$product"; then exit 1; fi
git -C "$MARREQ_DEVOPS_STORE/$version_two" remote set-url origin https://github.com/MarreqSW/DevOps.git
git -C "$MARREQ_DEVOPS_STORE/$version_two" update-index --assume-unchanged scripts/ssh-deploy.sh
printf '\n# tampered\n' >> "$MARREQ_DEVOPS_STORE/$version_two/scripts/ssh-deploy.sh"
if "$root/scripts/require-devops.sh" "$product"; then exit 1; fi
git -C "$product" checkout -q --detach "$first"
[[ "$("$root/scripts/require-devops.sh" "$product")" == "$MARREQ_DEVOPS_STORE/$version_one/scripts" ]]

# Rehearse the two product installers against the existing verified revision.
# Neither the host's systemd nor the host's authorized_keys is touched.
mkdir "$product/scripts" "$work/home"
cp "$root"/scripts/{deploy-release.sh,deploy_release.py,devops-toolbox.sh,install-production-backup.sh,install-production-cd.sh,marreq-production-backup.sh,production-deploy-entry.sh,provision-devops.sh,require-devops.sh} "$product/scripts/"
cat > "$work/bin/systemctl" <<'MOCK'
#!/usr/bin/env bash
set -Eeuo pipefail
[[ "$1" == --user ]]
case "$2" in show-environment|daemon-reload|enable|list-timers) ;; *) exit 1 ;; esac
MOCK
chmod +x "$work/bin/systemctl"
ssh-keygen -q -t ed25519 -N '' -f "$work/fixture-key"
export HOME="$work/home" MARREQ_REPO_ROOT="$product" XDG_CONFIG_HOME="$work/home/.config"
for _ in 1 2; do
  "$product/scripts/install-production-cd.sh" "$(< "$work/fixture-key.pub")"
done
test "$(grep -c 'github-actions-marreq-production-deploy' "$HOME/.ssh/authorized_keys")" = 1
grep -F "export MARREQ_REPO_ROOT=$product MARREQ_DEVOPS_STORE=$MARREQ_DEVOPS_STORE" "$HOME/bin/marreq-deploy-entry"
grep -Fx "Environment=MARREQ_DEVOPS_STORE=$MARREQ_DEVOPS_STORE" "$XDG_CONFIG_HOME/systemd/user/marreq-backup.service"
test "$(stat -c %a "$HOME/.ssh/authorized_keys")" = 600
