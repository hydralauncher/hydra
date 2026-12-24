import type { WidgetProps } from "../widget-props";
import { HadesWidget, HxTip, type HadesView } from "./hades-widget";

const KINDS = ["Common", "Rare", "Legendary"] as const;

const label = ({ sample, text }: HadesView) => {
  const all = sample.fishing.flatMap((biome) => biome.fish);
  return `${text.G("fishChapter")}: ${text.L("caught", { a: all.filter((fish) => fish.n).length, b: all.length })}`;
};

function render({ sample, text, I }: HadesView) {
  const all = sample.fishing.flatMap((biome) => biome.fish);
  const got = all.filter((fish) => fish.n).length;
  return (
    <div className="body fi2">
      <div className="ttl f-title">
        <span>{text.G("fishChapter")}</span>
        <span className="c f-ui num">
          {got} / {all.length}
        </span>
      </div>
      <div className="grid">
        {sample.fishing.map((biome) => (
          <div key={`bn-${biome.biome}`} className="bn f-ui">
            {text.R("biome", biome.biome)}
          </div>
        ))}
        {KINDS.flatMap((kind) =>
          sample.fishing.map((biome) => {
            const fish = biome.fish.find((entry) => entry.kind === kind);
            if (!fish) return <div key={`${kind}-${biome.biome}`} />;
            const name = fish.n
              ? (text.T("fish", fish.id) ?? fish.id)
              : text.G("undiscovered");
            const region = text.R("biome", biome.biome);
            const count = fish.n ? `× ${text.N(fish.n)}` : "";
            return (
              <HxTip
                key={`${kind}-${biome.biome}`}
                className={`fs ${fish.n ? "" : "no"} a`}
                name={name}
                sub={region}
                body={count}
                aria-label={[name, region, fish.n ? text.N(fish.n) : ""]
                  .filter(Boolean)
                  .join(", ")}
              >
                <img src={I(`fish:${fish.id}`)} alt="" />
                <span className="n f-ui num">{count || "?"}</span>
              </HxTip>
            );
          })
        )}
      </div>
    </div>
  );
}

export function HxFishingWidget(props: Readonly<WidgetProps>) {
  return (
    <HadesWidget
      {...props}
      type="g_hades_fishing"
      label={label}
      render={render}
    />
  );
}
