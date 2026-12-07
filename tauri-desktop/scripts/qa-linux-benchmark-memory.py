"""Read resident, proportional and private resident KiB for one Linux process tree."""

import argparse
import json
from pathlib import Path


COUNTERS = ("Rss", "Pss", "Private_Clean", "Private_Dirty", "Private_Hugetlb")


def identity(entry):
    stat = (entry / "stat").read_text(encoding="utf-8", errors="replace")
    fields = stat.rsplit(")", 1)[1].split()
    return int(fields[1]), int(fields[19])


def process_tree(proc, root_pid):
    parents = {}
    starts = {}
    for entry in proc.iterdir():
        if not entry.name.isdecimal():
            continue
        pid = int(entry.name)
        try:
            parents[pid], starts[pid] = identity(entry)
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
    if root_pid not in starts:
        raise ValueError(f"Process {root_pid} is unavailable")
    tree = {root_pid}
    pending = [root_pid]
    while pending:
        parent = pending.pop()
        children = [pid for pid, candidate in parents.items()
                    if candidate == parent and pid not in tree]
        tree.update(children)
        pending.extend(children)
    return {pid: starts[pid] for pid in tree}


def counters(entry):
    values = {}
    with (entry / "smaps_rollup").open(encoding="ascii") as stream:
        for line in stream:
            label, _, value = line.partition(":")
            if label in COUNTERS:
                quantity, unit = value.split()
                if unit != "kB":
                    raise ValueError(f"Unexpected unit for {label}: {unit}")
                values[label] = int(quantity)
    if not set(COUNTERS[:-1]) <= values.keys():
        raise ValueError(f"Incomplete memory counters for process {entry.name}")
    return values


def sample(proc, root_pid):
    tree = process_tree(proc, root_pid)
    values = {}
    for pid, expected_start in sorted(tree.items()):
        entry = proc / str(pid)
        try:
            if identity(entry)[1] != expected_start:
                continue
            row = counters(entry)
            if identity(entry)[1] == expected_start:
                values[pid] = row
        except (FileNotFoundError, ProcessLookupError):
            continue
    if root_pid not in values:
        raise ValueError(f"Root process {root_pid} changed during sampling")
    return {
        "processes": len(values),
        "rss_kib": sum(row["Rss"] for row in values.values()),
        "pss_kib": sum(row["Pss"] for row in values.values()),
        "private_resident_kib": sum(row["Private_Clean"] + row["Private_Dirty"]
                                    + row.get("Private_Hugetlb", 0) for row in values.values()),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root_pid", type=int)
    args = parser.parse_args()
    print(json.dumps(sample(Path("/proc"), args.root_pid)))
