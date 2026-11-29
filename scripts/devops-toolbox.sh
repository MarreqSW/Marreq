# shellcheck shell=bash
# Shared product policy for provisioning and verifying the committed DevOps toolbox.
DEVOPS_ORIGIN=https://github.com/MarreqSW/DevOps.git
DEVOPS_API=1

toolbox_fail() { printf 'DevOps toolbox: %s\n' "$*" >&2; return 1; }

committed_toolbox_pin() {
  local checkout=$1 revision=$2 entry mode kind commit path
  [[ "$(git -C "$checkout" --no-replace-objects config --blob "$revision:.gitmodules" --get-all submodule.devops.url)" == "$DEVOPS_ORIGIN" &&
     "$(git -C "$checkout" --no-replace-objects config --blob "$revision:.gitmodules" --get-all submodule.devops.path)" == devops ]] ||
    { toolbox_fail 'unexpected committed submodule origin or path'; return 1; }
  entry=$(git -C "$checkout" --no-replace-objects ls-tree "$revision" -- devops) || return 1
  read -r mode kind commit path <<< "$entry"
  [[ "$mode" == 160000 && "$kind" == commit && "$path" == devops && "$commit" =~ ^[a-f0-9]{40}$ ]] ||
    { toolbox_fail 'the selected Marreq commit has no valid DevOps gitlink'; return 1; }
  printf '%s\n' "$commit"
}

verify_toolbox_checkout() {
  local checkout=$1 pin=$2 file entry mode kind oid path actual
  [[ -d "$checkout" && ! -L "$checkout" && -O "$checkout" && -e "$checkout/.git" && ! -L "$checkout/.git" ]] ||
    { toolbox_fail 'the installation is missing or is not an owned Git checkout'; return 1; }
  [[ "$(git -C "$checkout" config --local --get-all remote.origin.url)" == "$DEVOPS_ORIGIN" ]] ||
    { toolbox_fail 'the installation has an unexpected Git origin'; return 1; }
  [[ "$(git -C "$checkout" --no-replace-objects rev-parse --verify HEAD)" == "$pin" ]] ||
    { toolbox_fail 'the checkout revision does not match the selected Marreq gitlink'; return 1; }
  [[ -d "$checkout/scripts" && ! -L "$checkout/scripts" ]] ||
    { toolbox_fail 'missing or invalid operational scripts directory'; return 1; }
  for file in OPERATIONS_API scripts/{backup-retention,compose-deploy,http-check,operation-lock,publish-backup,publish-file,ssh-deploy}.sh; do
    entry=$(git -C "$checkout" --no-replace-objects ls-tree "$pin" -- "$file") || return 1
    read -r mode kind oid path <<< "$entry"
    [[ "$kind" == blob && "$path" == "$file" && -f "$checkout/$file" &&
       ! -L "$checkout/$file" && -O "$checkout/$file" ]] ||
      { toolbox_fail "missing or invalid file $file"; return 1; }
    case "$file" in
      OPERATIONS_API) [[ "$mode" == 100644 ]] || return 1 ;;
      *) [[ "$mode" == 100755 && -x "$checkout/$file" ]] ||
           { toolbox_fail "tool is not executable: $file"; return 1; } ;;
    esac
    # Hash bytes directly. Git index flags or cached stat information must not
    # hide changes to an executable on the deployment host.
    actual=$(git -C "$checkout" hash-object --no-filters -- "$file") || return 1
    [[ "$actual" == "$oid" ]] || { toolbox_fail "modified operational file $file"; return 1; }
  done
  [[ "$(< "$checkout/OPERATIONS_API")" == "$DEVOPS_API" ]] ||
    { toolbox_fail "incompatible operations API, expected $DEVOPS_API"; return 1; }
}
