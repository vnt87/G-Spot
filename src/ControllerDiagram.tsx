import { useId } from "react";
import { faceButtonColor, faceButtonPosition, gamepadButtonLabel } from "./controllerLabels";
import { translate } from "./i18n";
import type { ControllerScheme, Language } from "./types";

const faceCenters = {
  bottom: [360, 135], right: [385, 110], left: [335, 110], top: [360, 85],
} as const;

function Stick({ x, y }: { x: number; y: number }) {
  return (
    <g transform={`translate(${x} ${y})`}>
      <circle r="26" fill="var(--plate-shadow)" strokeWidth="1.6" />
      <circle cy="-1" r="21" fill="var(--plate-ink)" />
      <circle cy="-3" r="18" fill="var(--plate-mid)" />
      <circle cy="-3" r="14" fill="none" />
      <path d="M-17 -7a18 18 0 0 1 16-14" fill="none" stroke="var(--plate-paper)" />
    </g>
  );
}

export default function ControllerDiagram({ scheme, language }: { scheme: ControllerScheme; language: Language }) {
  const hatch = useId();
  const symmetric = scheme === "playstation";
  const label = (i: number) => gamepadButtonLabel(i, scheme);
  const faces = symmetric ? translate(language, "psDiagramFaces") : [0, 1, 2, 3].map(label).join(", ");
  const buttons = [faces, ...[4, 5, 6, 7, 8, 9].map(label)].join(", ");
  const description = `${translate(language, "controllerDiagram", { buttons })}. ${translate(language, symmetric ? "sticksPaired" : "sticksOffset")}`;
  return (
    <div className="controller-diagram" role="img" aria-label={description}>
      <svg viewBox="0 0 500 252" aria-hidden="true" focusable="false" stroke="currentColor" strokeLinejoin="round" strokeLinecap="round">
        <defs>
          <pattern id={hatch} width="5" height="5" patternUnits="userSpaceOnUse">
            <path d="M-1 1l2-2M0 5l5-5M4 6l2-2" strokeWidth=".8" />
          </pattern>
        </defs>
        {/* Registration marks frame the plate without competing with its leaders. */}
        <path d="M9 17V9h8m466 0h8v8M9 235v8h8m466 0h8v-8" fill="none" opacity=".45" />
        {[false, true].map((right) => (
          <g key={String(right)} transform={right ? "translate(500 0) scale(-1 1)" : undefined}>
            <path d="M113 59l8-22q2-7 10-9l22-3q8-1 11 7l5 17z" fill="var(--plate-mid)" strokeWidth="2" />
            <path d="M102 74l6-23q2-8 12-10l45-7q10-1 13 10l2 9z" fill="var(--plate-shell)" strokeWidth="2.3" />
          </g>
        ))}
        <path fill="var(--plate-shell)" strokeWidth="3.7" d="M250 58c-27 0-49-1-70-9-25-10-56-8-75 9-13 11-18 30-24 54-8 33-17 72-15 98 1 18 11 27 25 24 16-4 33-25 48-44 10-13 17-20 28-15 12 6 15 15 33 15 16 0 21-10 34-10h32c13 0 18 10 34 10 18 0 21-9 33-15 11-5 18 2 28 15 15 19 32 40 48 44 14 3 24-6 25-24 2-26-7-65-15-98-6-24-11-43-24-54-19-17-50-19-75-9-21 8-43 9-70 9Z" />
        {[false, true].map((right) => (
          <g key={String(right)} transform={right ? "translate(500 0) scale(-1 1)" : undefined}>
            <path d="M72 213c10-12 19-34 27-52 9-19 17-19 30-12l24 13c-13 9-23 30-44 52-15 16-27 24-37-1Z" fill={`url(#${hatch})`} strokeWidth="1.1" />
            <path d="M85 128c7-25 8-49 27-64 14-11 35-14 52-10" fill="none" strokeWidth="1.2" />
          </g>
        ))}
        <path d="M190 66q60 14 120 0l-11 16q-49 8-98 0Z" fill="var(--plate-shadow)" />
        <g transform={symmetric ? "translate(140 110)" : "translate(198 158)"}>
          <circle r={symmetric ? 32 : 25} fill="var(--plate-shadow)" />
          <g transform={symmetric ? undefined : "scale(.78)"}>
            <path d="M-8-23H8v15h15V8H8v15H-8V8h-15V-8h15Z" fill="var(--plate-ink)" strokeWidth="2" />
            <path d="m-4-13 4-5 4 5m5 9 5 4-5 4m-9 5-4 5-4-5m-5-9-5-4 5-4" fill="none" stroke="var(--plate-mid)" strokeWidth="1.6" />
          </g>
        </g>
        <Stick x={symmetric ? 198 : 140} y={symmetric ? 158 : 110} />
        <Stick x={302} y={158} />
        {[8, 9].map((i) => (
          <g key={i} transform={`translate(${i === 8 ? 218 : 282} 99)`}>
            <rect x="-10" width="20" height="6" rx="3" fill="var(--plate-ink)" />
            <text y="23" className="plate-system">{label(i)}</text>
          </g>
        ))}
        {[0, 1, 2, 3].map((i) => {
          const [x, y] = faceCenters[faceButtonPosition(i)!];
          return (
            <g key={i} transform={`translate(${x} ${y})`}>
              <circle r="12" fill="var(--plate-shadow)" />
              <circle cy="-1" r="10.5" fill="var(--plate-cap)" />
              <text y="-.5" className="plate-face" fill={faceButtonColor(i, scheme) ?? "currentColor"}>{label(i)}</text>
            </g>
          );
        })}
        {[false, true].map((right) => (
          <g key={String(right)}>
            <g transform={right ? "translate(500 0) scale(-1 1)" : undefined} fill="none" strokeWidth="1.35">
              <path d="M55 22h42l34 10M55 54h32l31-7" />
              <circle cx="131" cy="32" r="2" fill="currentColor" />
              <circle cx="118" cy="47" r="2" fill="currentColor" />
            </g>
            <text x={right ? 462 : 38} y="23" className="plate-callout">{label(right ? 7 : 6)}</text>
            <text x={right ? 462 : 38} y="55" className="plate-callout">{label(right ? 5 : 4)}</text>
          </g>
        ))}
      </svg>
    </div>
  );
}
