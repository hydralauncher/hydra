import type { CSSProperties } from "react";
import cn from "classnames";
import {
  readCharacters,
  readMessages,
  FIT_TITLE_PX,
  FIT_NAME_PX,
} from "./lis-data";
import { characterName } from "./lis-lookup";
import {
  bookBox,
  isTall,
  isWide,
  pageDesk,
  paperOffset,
  readingDesk,
  spreadDesk,
} from "./lis-geometry";
import { lisWidget, type LisView } from "./lis-widget";
import { Corners, Spread } from "./lis-journal";
import {
  Art,
  Book,
  BookStand,
  Empty,
  Fade,
  Nav,
  Note,
  Scratch,
  Tip,
  spoken,
  tipProps,
  usePage,
} from "./lis-parts";

type Characters = NonNullable<ReturnType<typeof readCharacters>>;
type Messages = NonNullable<ReturnType<typeof readMessages>>;
type Person = Characters["characters"][number];
type Contact = Messages["contacts"][number];

const WIDE_LIST_ROWS = 10;
const LIST_ROWS = 5;
const TOP_PEOPLE = { least: 4, most: 6 };
const PERSON_PX = 92;
const CONTACT_PX = 84;
const CARD_ROW_WIDTH = 230;
const WIDE_PHONE_WIDTH = 480;
const BIG_PORTRAIT_PX = 124;
const MAX_PORTRAIT_PX = 82;
const LEFT_PAGE_END = -1;

const topCount = (room: number, each: number) =>
  Math.max(
    TOP_PEOPLE.least,
    Math.min(TOP_PEOPLE.most, Math.floor(room / each))
  );

const pageSide = (item: [string, number, ...unknown[]]) =>
  item[1] < LEFT_PAGE_END ? 0 : 1;

const FIT_COUNT_PX = 9;

const ORDER = [
  "chloe",
  "max",
  "warren",
  "kate",
  "victoria",
  "nathan",
  "jefferson",
  "joyce",
  "david",
  "frank",
  "wells",
  "rachel",
];

const AVATARS: Record<string, string> = {
  "Max's mother": "t_mom",
  "Max's father": "t_dad",
  "Mr. Jefferson": "t_jefferson",
  David: "t_david",
  "Principal Wells": "t_wells",
};

interface Known extends Person {
  key: string;
  title: string;
}

function CharacterPages({
  known,
  rows,
  view,
}: Readonly<{
  known: Known[];
  rows: (person: Person) => [string, string][];
  view: LisView;
}>) {
  const { w, data, text } = view;
  const desk = readingDesk(w);
  const leaves = known.flatMap(
    (person): { person: Known; side: number | undefined }[] => {
      if (desk.spread) return [{ person, side: undefined }];
      const items = data.cht[person.key] ?? [];
      return [0, 1]
        .filter((side) => items.some((item) => pageSide(item) === side))
        .map((side) => ({ person, side }));
    }
  );
  const [index, go] = usePage(0, leaves.length);
  const leaf = leaves[index];
  if (!leaf) return <Empty />;
  const { person, side } = leaf;
  const offset = side === undefined ? 0 : paperOffset(desk, side);
  const items = data.cht[person.key] ?? [];
  return (
    <>
      <Note desk={desk}>
        <Fade id={person.key}>
          <div className="lis-cst">
            <b className="lis-wob" data-fit={FIT_TITLE_PX}>
              {person.title}
            </b>
            {rows(person).map(([label, amount]) => (
              <p key={label}>
                <b>{amount}</b>
                <span>{label}</span>
              </p>
            ))}
          </div>
        </Fade>
      </Note>
      <BookStand desk={desk}>
        <Fade id={`${index}`}>
          <Book desk={desk} seed={8} offset={offset}>
            <div className="lis-sh">
              <Art
                id={`p_${person.key}`}
                className="lis-ov"
                style={{ left: -offset }}
              />
              <Spread
                items={
                  side === undefined
                    ? items
                    : items.filter((item) => pageSide(item) === side)
                }
                words={text.b}
                offset={offset}
              />
            </div>
          </Book>
        </Fade>
        <Corners index={index} length={leaves.length} onGo={go} />
      </BookStand>
    </>
  );
}

function Characters({
  value,
  view,
}: Readonly<{ value: Characters; view: LisView }>) {
  const { z, w, t, n, data, text } = view;
  const known: Known[] = ORDER.flatMap((key) => {
    const name = data.stat[key];
    const person = value.characters.find((item) => item.name === name);
    return person ? [{ ...person, key, title: characterName(text, name) }] : [];
  });
  const talkative = known
    .filter((person) => person.key !== "max")
    .sort((a, b) => b.lines - a.lines);
  if (!known.length || (!isTall(z) && !talkative.length)) {
    return <Empty />;
  }

  const rows = (person: Person): [string, string][] =>
    (
      [
        [t("widget_lis_lines"), person.lines],
        [t("widget_lis_talked"), person.talked],
        [t("widget_lis_messages"), person.texts],
      ] as const
    ).flatMap(([label, amount]) => (amount ? [[label, n(amount)]] : []));
  const chats = (person: Person): [string, string][] => [
    [t("widget_lis_talked"), n(person.talked)],
    [t("widget_lis_messages"), n(person.texts)],
  ];

  if (z === "1x1") {
    const person = talkative[0];
    return (
      <>
        <Scratch kind={3} />
        <div
          className={cn("lis-c1 lis-host", {
            "lis-col": w < CARD_ROW_WIDTH,
          })}
          {...tipProps(
            spoken(
              `${person.title} ${n(person.lines)} ${t("widget_lis_lines")}`,
              chats(person)
            ),
            0
          )}
        >
          <Art id={`c_${person.key}`} />
          <div>
            <span className="lis-who" data-fit="13">
              {person.title}
            </span>
            <b>{n(person.lines)}</b>{" "}
            <span className="lis-wl">{t("widget_lis_lines")}</span>
          </div>
          <Tip rows={chats(person)} />
        </div>
      </>
    );
  }
  if (z === "2x1") {
    return (
      <>
        <Scratch kind={3} />
        <div className="lis-hd">
          <span className="lis-h" data-fit={FIT_TITLE_PX}>
            {t("widget_lis_lines")}
          </span>
        </div>
        <div className="lis-ch4 lis-rov">
          {talkative.slice(0, topCount(w - 28, PERSON_PX)).map((person, i) => (
            <div
              key={person.key}
              className="lis-host"
              {...tipProps(
                spoken(`${person.title} ${n(person.lines)}`, chats(person)),
                i
              )}
            >
              <Art id={`c_${person.key}`} />
              <span data-fit="11">{person.title}</span>
              <b>{n(person.lines)}</b>
              <Tip rows={chats(person)} />
            </div>
          ))}
        </div>
      </>
    );
  }
  if (z === "2x2") {
    const big = isWide(w);
    const desk = big ? spreadDesk(w) : pageDesk(w);
    const size = big
      ? BIG_PORTRAIT_PX
      : Math.min(MAX_PORTRAIT_PX, (bookBox(desk).h - 20) / 3 - 18);
    return (
      <BookStand desk={desk}>
        <Book
          desk={desk}
          seed={7}
          offset={paperOffset(desk, big ? undefined : 1)}
        />
        <div
          className={cn("lis-chs lis-rov", { "lis-six": big })}
          style={{ "--lis-s": `${size}px` } as CSSProperties}
        >
          {known.map((person, i) => (
            <div
              key={person.key}
              className="lis-host"
              {...tipProps(spoken(person.title, rows(person)), i)}
            >
              <Art id={`c_${person.key}`} />
              <span data-fit={FIT_NAME_PX}>{person.title}</span>
              <Tip rows={rows(person)} />
            </div>
          ))}
        </div>
      </BookStand>
    );
  }
  return <CharacterPages known={known} rows={rows} view={view} />;
}

function Messages({
  value,
  view,
}: Readonly<{ value: Messages; view: LisView }>) {
  const { z, w, t, n, short, data, text } = view;
  const contacts = value.contacts
    .map((contact) => ({
      ...contact,
      title: characterName(text, contact.name),
      avatar:
        AVATARS[contact.name] ??
        (data.thumbs.includes(contact.name.toLowerCase())
          ? `t_${contact.name.toLowerCase()}`
          : "t_privatenumber"),
    }))
    .sort((a, b) => b.received - a.received || a.title.localeCompare(b.title));
  const wide = isWide(w);
  const per = wide ? WIDE_LIST_ROWS : LIST_ROWS;
  const pages = Math.ceil(contacts.length / per);
  const [index, go] = usePage(0, pages);

  const unread = (contact: Contact) => contact.received - contact.read;

  if (z === "2x1") {
    return (
      <>
        <div className="lis-dv" />
        <div className="lis-mtop">
          <div>
            <b>{n(value.received)}</b>
            <span className="lis-lab">{t("widget_lis_messages")}</span>
          </div>
          <div>
            <b>{n(value.read)}</b>
            <span className="lis-lab">{t("widget_lis_read")}</span>
          </div>
          {w >= WIDE_PHONE_WIDTH && (
            <div>
              <b>{n(value.received - value.read)}</b>
              <span className="lis-lab">{t("widget_lis_unread")}</span>
            </div>
          )}
        </div>
        <div className="lis-mrow lis-rov">
          {contacts.slice(0, topCount(w - 60, CONTACT_PX)).map((contact, i) => {
            const rows: [string, string][] = [
              [t("widget_lis_read"), n(contact.read)],
              [t("widget_lis_unread"), n(unread(contact))],
            ];
            return (
              <div
                key={contact.name}
                className="lis-host"
                {...tipProps(
                  spoken(`${contact.title} ${n(contact.received)}`, rows),
                  i
                )}
              >
                <Art id={contact.avatar} />
                <span data-fit={FIT_COUNT_PX}>{short(contact.received)}</span>
                <Tip rows={rows} />
              </div>
            );
          })}
        </div>
      </>
    );
  }
  return (
    <>
      <div className="lis-dv" />
      <div className="lis-stb">
        <span>
          {t("widget_lis_messages")} {n(value.received)}
        </span>
        <span>
          {t("widget_lis_unread")} {n(value.received - value.read)}
        </span>
      </div>
      <Fade id={`${index}`}>
        <div className={cn("lis-scr lis-rov", { "lis-c2": wide })}>
          {contacts.slice(index * per, index * per + per).map((contact, i) => {
            const rows: [string, string][] = [
              [t("widget_lis_received"), n(contact.received)],
              [t("widget_lis_read"), n(contact.read)],
              [t("widget_lis_unread"), n(unread(contact))],
            ];
            return (
              <div
                key={contact.name}
                className={`lis-ct lis-host${unread(contact) ? " lis-unread" : ""}`}
                {...tipProps(spoken(contact.title, rows), i)}
              >
                <Art id={contact.avatar} className="lis-av" />
                <span data-fit={FIT_NAME_PX}>{contact.title}</span>
                <b>{n(contact.received)}</b>
                <i />
                <Tip rows={rows} />
              </div>
            );
          })}
        </div>
      </Fade>
      <Nav
        index={index}
        length={pages}
        label={`${index + 1}/${pages}`}
        onGo={go}
      />
    </>
  );
}

export const LisCharactersWidget = lisWidget({
  type: "g_lis_characters",
  read: readCharacters,
  render: (value, view) => <Characters value={value} view={view} />,
});

export const LisMessagesWidget = lisWidget({
  type: "g_lis_messages",
  read: readMessages,
  render: (value, view) => <Messages value={value} view={view} />,
});
