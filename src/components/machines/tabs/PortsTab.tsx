import { open } from "@tauri-apps/plugin-shell";
import { ExternalLink } from "lucide-react";
import type { Machine } from "@/lib/types";

function autoPortsEnabled(machine: Machine): boolean {
  const v = machine.auto_ports;
  if (v === true) return true;
  if (v && typeof v === "object") return (v as { enabled?: boolean }).enabled !== false;
  return false;
}

export function PortsTab({ machine }: { machine: Machine }) {
  if (machine.ports.length === 0) {
    return (
      <div className="space-y-3 p-6 text-sm text-fg-muted">
        <div>
          No ports mapped. Add{" "}
          <code className="rounded bg-bg-card px-1">-p HOST:GUEST[/udp]</code>{" "}
          when creating the machine.
        </div>
        {autoPortsEnabled(machine) && (
          <div className="rounded-md border border-border bg-bg-card/40 p-3 text-xs">
            <span className="text-fg">Auto-ports is on</span> — every TCP port
            the workload listens on is published on host loopback at the same
            port while it listens (ports below 1024 are skipped).
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="space-y-3 p-6">
      {autoPortsEnabled(machine) && (
        <div className="rounded-md border border-border bg-bg-card/40 p-3 text-xs text-fg-muted">
          <span className="text-fg">Auto-ports is on</span> — additional TCP
          ports the workload listens on are published on host loopback
          automatically.
        </div>
      )}
      <table className="w-full text-sm">
        <thead className="text-left text-xs uppercase tracking-wide text-fg-muted">
          <tr className="border-b border-border">
            <th className="py-2 font-medium">Host</th>
            <th className="py-2 font-medium">Guest</th>
            <th className="py-2 font-medium">Protocol</th>
            <th className="py-2 font-medium">Open</th>
          </tr>
        </thead>
        <tbody>
          {machine.ports.map((p, i) => {
            const url = `http://localhost:${p.host}`;
            const canOpen = (p.protocol || "tcp").toLowerCase() === "tcp";
            return (
              <tr key={i} className="border-b border-border/60">
                <td className="py-2 font-mono">{p.host}</td>
                <td className="py-2 font-mono">{p.guest}</td>
                <td className="py-2 uppercase text-fg-muted">
                  {(p.protocol || "tcp").toLowerCase()}
                </td>
                <td className="py-2">
                  {canOpen ? (
                    <button
                      onClick={() => open(url)}
                      className="inline-flex items-center gap-1.5 text-accent hover:underline"
                    >
                      {url}
                      <ExternalLink className="h-3.5 w-3.5" />
                    </button>
                  ) : (
                    <span className="text-fg-muted">—</span>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
