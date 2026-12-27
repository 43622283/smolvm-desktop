import { useMemo } from "react";
import { HardDrive, Lock } from "lucide-react";
import { useMachinesStore } from "@/hooks/useMachines";
import { volumeMode, type VolumeMount } from "@/lib/types";

interface MountRow {
  host_path: string;
  guest_path: string;
  mode: string;
  machines: string[];
}

export function VolumesView({
  onViewMachines,
}: {
  onViewMachines: (name: string) => void;
}) {
  const machines = useMachinesStore((s) => s.machines);
  const rows = useMemo(() => aggregate(machines), [machines]);

  return (
    <div className="flex h-full flex-col">
      <header className="border-b border-border bg-bg px-6 py-4">
        <h1 className="text-xl font-semibold">Volumes</h1>
        <p className="text-sm text-fg-muted">
          {rows.length === 0
            ? "No mounts configured on any machine"
            : `${rows.length} mount${rows.length === 1 ? "" : "s"} across your machines`}
        </p>
      </header>

      <div className="border-b border-border bg-bg/50 px-6 py-2 text-xs text-fg-muted">
        Shared folders and mounts (<code>-v HOST:GUEST[:ro|rw|staged]</code>),
        grouped by <code>HOST:GUEST</code>. <code>staged</code> runs from a
        guest-local copy that is mirrored back to the host on{" "}
        <code>machine sync</code> or graceful stop.
      </div>

      <div className="flex-1 overflow-auto">
        {rows.length === 0 ? (
          <EmptyState />
        ) : (
          <table className="w-full text-sm">
            <thead className="sticky top-0 bg-bg text-left text-xs uppercase tracking-wide text-fg-muted">
              <tr className="border-b border-border">
                <th className="px-6 py-3 font-medium">Host path</th>
                <th className="px-6 py-3 font-medium">Guest path</th>
                <th className="px-6 py-3 font-medium">Mode</th>
                <th className="px-6 py-3 font-medium">Machines</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr
                  key={`${r.host_path} ${r.guest_path} ${r.mode}`}
                  className="border-b border-border/60 hover:bg-bg-card/40"
                >
                  <td className="px-6 py-3 font-mono text-xs break-all">
                    {r.host_path || (
                      <span className="text-fg-muted">(machine disk)</span>
                    )}
                  </td>
                  <td className="px-6 py-3 font-mono text-xs break-all">
                    {r.guest_path}
                  </td>
                  <td className="px-6 py-3">
                    {r.mode === "ro" ? (
                      <span className="inline-flex items-center gap-1 text-xs text-fg-muted">
                        <Lock className="h-3 w-3" />
                        read-only
                      </span>
                    ) : r.mode === "staged" ? (
                      <span
                        title="Guest-local copy, mirrored back on sync/graceful stop"
                        className="text-xs text-starting"
                      >
                        staged
                      </span>
                    ) : (
                      <span className="text-xs text-fg-muted">read-write</span>
                    )}
                  </td>
                  <td className="px-6 py-3">
                    <div className="flex flex-wrap gap-1">
                      {r.machines.map((name) => (
                        <button
                          key={name}
                          onClick={() => onViewMachines(name)}
                          className="rounded-md border border-border bg-bg-card px-2 py-0.5 text-xs hover:bg-bg-card/70"
                        >
                          {name}
                        </button>
                      ))}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
}

function aggregate(
  machines: ReturnType<typeof useMachinesStore.getState>["machines"],
): MountRow[] {
  const key = (m: VolumeMount) =>
    `${m.host_path} ${m.guest_path} ${volumeMode(m)}`;
  const map = new Map<string, MountRow>();
  for (const machine of machines) {
    for (const mount of machine.mounts) {
      const k = key(mount);
      const existing = map.get(k);
      if (existing) {
        existing.machines.push(machine.name);
      } else {
        map.set(k, {
          host_path: mount.host_path,
          guest_path: mount.guest_path,
          mode: volumeMode(mount),
          machines: [machine.name],
        });
      }
    }
  }
  return [...map.values()].sort(
    (a, b) =>
      a.host_path.localeCompare(b.host_path) ||
      a.guest_path.localeCompare(b.guest_path),
  );
}

function EmptyState() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 p-12 text-center text-fg-muted">
      <HardDrive className="h-10 w-10 text-fg-muted/60" />
      <p className="text-base">No volumes yet.</p>
      <p className="max-w-md text-sm">
        Add{" "}
        <code className="rounded bg-bg-card px-1 font-mono text-xs">
          -v HOST:GUEST[:ro|rw|staged]
        </code>{" "}
        mounts when creating a machine to see them here.
      </p>
    </div>
  );
}
