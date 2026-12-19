#!/usr/bin/env bash
# The lab's scenarios (tests/lab): peers in homes behind routers with the
# kernel's NAT, in Linux network namespaces, one test at a time (nextest's
# profile `lab`). No root, but a user namespace, the kernel's modules for
# bridges, veths, netem, tbf and nftables, and nft, tc and ip on the PATH, which
# the dev shell has; it checks for them first and says in one line what is
# missing. Arguments go on to nextest, such as the name of a test. Not inside
# Claude's sandbox, which denies user namespaces.
set -euo pipefail
cd "$(dirname "$0")/../.."

if command -v unshare >/dev/null && ! error=$(unshare --user true 2>&1); then
    echo "lab.sh: no user namespace for the lab (${error#unshare: }): look at the sysctls user.max_user_namespaces, kernel.unprivileged_userns_clone and kernel.apparmor_restrict_unprivileged_userns" >&2
    exit 1
fi
missing=""
for module in bridge veth sch_netem sch_tbf nf_tables; do
    [ -d "/sys/module/$module" ] || modinfo "$module" >/dev/null 2>&1 || missing="$missing $module"
done
if [ -n "$missing" ]; then
    gone=""
    [ -d "/lib/modules/$(uname -r)" ] || gone=": /lib/modules/$(uname -r) is gone, as after an update of the kernel; reboot"
    echo "lab.sh: the kernel cannot load$missing for the lab$gone" >&2
    exit 1
fi
for tool in nft tc ip; do
    if ! command -v "$tool" >/dev/null; then
        echo "lab.sh: the lab needs $tool on the PATH, of nftables and iproute2, which the dev shell has" >&2
        exit 1
    fi
done

exec cargo nextest run -p niketsu-testlab --profile lab "$@"
