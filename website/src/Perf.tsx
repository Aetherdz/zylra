import type { CSSProperties } from "react";
import type { Copy } from "./i18n";
import {
  FRAGMENT_SWEEP,
  MEMORY_TABLE,
  MEMORY_VS_PRISM,
  PERF_SOURCES,
  deltaPercent,
  fixed1,
} from "./perfData";

/* The Benchmarks section. Every bar is a plain list item with its value in
   text, so the numbers stay readable to screen readers and without CSS; the
   bars themselves grow in once the panel enters the viewport (see the
   `[data-reveal].is-in` rules in styles.css). */

const MEMORY_MAX = Math.max(
  ...MEMORY_VS_PRISM.flatMap((row) => [row.zylra, row.prism]),
);
const RATE_MAX = Math.max(...FRAGMENT_SWEEP.map((row) => row.mibPerSec));

const SOURCE_LINKS: Array<{ href: string; label: string }> = [
  { href: PERF_SOURCES.memory, label: "release-0.7.0-memory.json" },
  { href: PERF_SOURCES.fragments, label: "stage3-fragments-speed.json" },
  { href: PERF_SOURCES.notes, label: "stage4-unwind.md" },
  { href: PERF_SOURCES.baseline, label: "memory-baseline.md" },
];

export function PerfSection({ t }: { t: Copy }) {
  return (
    <section className="section" id="benchmarks" aria-labelledby="perf-title">
      <div className="wrap">
        <div className="panel perf-panel" data-reveal>
          <header className="panel-head">
            <span className="pill">
              <span className="perf-pill-dot" aria-hidden="true" />
              {t.folioPerf}
            </span>
            <h2 id="perf-title">{t.perfTitle}</h2>
            <p className="panel-lead">{t.perfLead}</p>
          </header>

          <div className="perf-grid">
            <div className="perf-card">
              <h3>{t.perfMemoryTitle}</h3>
              <p className="perf-card-lead">{t.perfMemoryLead}</p>

              <ul className="perf-bars">
                {MEMORY_VS_PRISM.map((row, index) => (
                  <li
                    key={row.label}
                    className="perf-scenario"
                    style={{ "--d": `${index * 140}ms` } as CSSProperties}
                  >
                    <span className="perf-scenario-name">{t[row.label]}</span>
                    <span className="perf-bar-row">
                      <span className="perf-bar-label">Zylra 0.7.0</span>
                      <span className="perf-bar-track" aria-hidden="true">
                        <i
                          className="perf-bar-fill is-zylra"
                          style={
                            {
                              "--w": `${((row.zylra / MEMORY_MAX) * 100).toFixed(2)}%`,
                              "--d": `${index * 140 + 90}ms`,
                            } as CSSProperties
                          }
                        />
                      </span>
                      <span className="perf-bar-value mono" dir="ltr">
                        {fixed1(row.zylra)}
                      </span>
                    </span>
                    <span className="perf-bar-row">
                      <span className="perf-bar-label">Prism 1.4.3</span>
                      <span className="perf-bar-track" aria-hidden="true">
                        <i
                          className="perf-bar-fill is-prism"
                          style={
                            {
                              "--w": `${((row.prism / MEMORY_MAX) * 100).toFixed(2)}%`,
                              "--d": `${index * 140 + 160}ms`,
                            } as CSSProperties
                          }
                        />
                      </span>
                      <span className="perf-bar-value mono" dir="ltr">
                        {fixed1(row.prism)}
                      </span>
                    </span>
                  </li>
                ))}
              </ul>

              <p className="perf-note">{t.perfMemoryNote}</p>
            </div>

            <div className="perf-card">
              <h3>{t.perfSweepTitle}</h3>
              <p className="perf-card-lead">{t.perfSweepLead}</p>

              <ol className="perf-columns">
                {FRAGMENT_SWEEP.map((row, index) => (
                  <li
                    key={row.connections}
                    className="perf-col"
                    style={{ "--d": `${index * 150 + 120}ms` } as CSSProperties}
                  >
                    <span className="perf-col-value mono" dir="ltr">
                      {row.mibPerSec.toFixed(2)}
                      <small> MiB/s</small>
                    </span>
                    <span className="perf-col-track" aria-hidden="true">
                      <i
                        className="perf-col-fill"
                        style={
                          {
                            "--h": `${((row.mibPerSec / RATE_MAX) * 100).toFixed(2)}%`,
                            "--d": `${index * 150 + 180}ms`,
                          } as CSSProperties
                        }
                      />
                    </span>
                    <span className="perf-col-x">
                      <b className="mono" dir="ltr">
                        {row.connections}
                      </b>{" "}
                      {t.perfConn}
                    </span>
                    <span className="perf-col-time mono" dir="ltr">
                      {row.seconds.toFixed(2)} s
                    </span>
                  </li>
                ))}
              </ol>

              <p className="perf-note">{t.perfSweepNote}</p>
            </div>
          </div>

          <h3 className="perf-table-title">{t.perfDeltaTitle}</h3>
          <div className="perf-table-wrap">
            <table className="perf-table">
              <thead>
                <tr>
                  <th scope="col">PSS · MiB</th>
                  <th scope="col">0.6.3</th>
                  <th scope="col">0.7.0</th>
                  <th scope="col">Δ</th>
                </tr>
              </thead>
              <tbody>
                {MEMORY_TABLE.map((row, index) => (
                  <tr
                    key={row.label}
                    style={{ "--i": index } as CSSProperties}
                  >
                    <th scope="row">{t[row.label]}</th>
                    <td className="mono" dir="ltr">
                      {fixed1(row.before)}
                    </td>
                    <td className="mono perf-after" dir="ltr">
                      {fixed1(row.after)}
                    </td>
                    <td className="mono perf-delta" dir="ltr">
                      {deltaPercent(row.before, row.after)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <p className="perf-caveat">{t.perfCaveat}</p>

          <footer className="perf-foot">
            <span className="perf-foot-label">{t.perfEvidence}</span>
            <ul className="perf-sources">
              {SOURCE_LINKS.map((source) => (
                <li key={source.href}>
                  <a href={source.href} target="_blank" rel="noreferrer">
                    {source.label}
                  </a>
                </li>
              ))}
            </ul>
          </footer>
        </div>
      </div>
    </section>
  );
}
