import type { WidgetProps } from "../widget-props";
import { MAX_RANK } from "./hades2-constants";
import { Hx2Img } from "./hades2-media";
import { Hades2Widget, Hx2Tip, type Hades2View } from "./hades2-widget";

const BADGE_PATTERN = /^Badge_Rank(\d+)_Tier(\d+)$/;
const FIRST_LETTER = "A".charCodeAt(0);

const badgeIcon = (id: string): string | null => {
  const match = BADGE_PATTERN.exec(id);
  if (!match) return null;
  const letter = String.fromCharCode(FIRST_LETTER + Number(match[1]) - 1);
  return `badge_${letter}${Number(match[2])}`;
};

const badgeName = (view: Hades2View, id: string) => {
  const named = view.text.T("badge", id);
  if (named && named !== id) return named;
  return view.text.L("rank", { n: view.data.rank });
};

const label = (view: Hades2View) => {
  const { badge } = view.data;
  return badge ? badgeName(view, badge) : view.text.L("noRank");
};

function render(view: Hades2View) {
  const { data, size, text } = view;
  const small = size === "1x1";
  const background = (
    <Hx2Img
      className="cover"
      src={view.src("bg/talent.jpg")}
      style={{ objectPosition: small ? "88% 30%" : "80% 35%" }}
    />
  );
  if (!data.badge) {
    return (
      <>
        {background}
        <div className="none a">{text.L("noRank")}</div>
      </>
    );
  }
  const icon = badgeIcon(data.badge);
  const badge = icon ? view.icon(icon) : undefined;
  const name = badgeName(view, data.badge);
  if (small) {
    return (
      <>
        {background}
        <Hx2Img className="rkbadge rkbadge--small a" src={badge} />
        <div className="nm nm--small a">{name}</div>
        <Hx2Tip
          as="div"
          className="tipcover"
          name={name}
          sub={text.L("rankOf", { a: data.rank, b: MAX_RANK })}
        />
      </>
    );
  }
  return (
    <>
      {background}
      <Hx2Img className="rkbadge a" src={badge} />
      <div className={badge ? "nm a" : "nm nm--plain a"}>{name}</div>
      <div className={badge ? "lb a" : "lb lb--plain a"}>
        {text.L("rankOf", { a: data.rank, b: MAX_RANK })}
      </div>
    </>
  );
}

export function HxRankWidget(props: Readonly<WidgetProps>) {
  return (
    <Hades2Widget
      {...props}
      type="g_hades2_rank"
      label={label}
      render={render}
    />
  );
}
