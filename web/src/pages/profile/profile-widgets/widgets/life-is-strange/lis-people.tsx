import {
  readCharacters,
  readMessages,
  FIT_TITLE_PX,
  FIT_NAME_PX,
  WIDE_BOOK,
  SQUARE_BOOK,
} from "./lis-data";
import { characterName } from "./lis-lookup";
import { lisWidget, type LisView } from "./lis-widget";
import { Spread } from "./lis-journal";
import {
  Arrow,
  Art,
  Book,
  Empty,
  Fade,
  Nav,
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
const TOP_PEOPLE = 4;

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

function Characters({
  value,
  view,
}: Readonly<{ value: Characters; view: LisView }>) {
  const { z, t, n, data, text } = view;
  const known: Known[] = ORDER.flatMap((key) => {
    const name = data.stat[key];
    const person = value.characters.find((item) => item.name === name);
    return person ? [{ ...person, key, title: characterName(text, name) }] : [];
  });
  const [index, go] = usePage(0, known.length);
  const talkative = known
    .filter((person) => person.key !== "max")
    .sort((a, b) => b.lines - a.lines);
  if (!known.length || (z !== "4x2" && z !== "2x2" && !talkative.length)) {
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
          className="lis-c1 lis-host"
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
            <b>{n(person.lines)}</b> {t("widget_lis_lines")}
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
          {talkative.slice(0, TOP_PEOPLE).map((person, i) => (
            <div
              key={person.key}
              className="lis-host"
              {...tipProps(
                spoken(`${person.title} ${n(person.lines)}`, chats(person)),
                i
              )}
            >
              <Art id={`c_${person.key}`} />
              <span data-fit={FIT_NAME_PX}>{person.title}</span>
              <b>{n(person.lines)}</b>
              <Tip rows={chats(person)} />
            </div>
          ))}
        </div>
      </>
    );
  }
  if (z === "2x2") {
    return (
      <>
        <Book {...SQUARE_BOOK} seed={7} right />
        <div className="lis-chs lis-rov">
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
      </>
    );
  }
  const person = known[index];
  return (
    <>
      <Fade id={person.key}>
        <Book {...WIDE_BOOK} seed={8}>
          <div className="lis-sh">
            <Art id={`p_${person.key}`} className="lis-ov" />
            <Spread
              items={data.cht[person.key] ?? []}
              words={text.b}
              offset={0}
            />
          </div>
        </Book>
        <div className="lis-cbar">
          <b className="lis-wob">{person.title}</b>
          {rows(person).map(([label, amount]) => (
            <p key={label}>
              {label}
              <b>{amount}</b>
            </p>
          ))}
        </div>
      </Fade>
      <div className="lis-cr">
        <Arrow step={-1} disabled={index <= 0} onGo={go} />
        <Arrow step={1} disabled={index >= known.length - 1} onGo={go} />
      </div>
    </>
  );
}

function Messages({
  value,
  view,
}: Readonly<{ value: Messages; view: LisView }>) {
  const { z, t, n, short, data, text } = view;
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
  const per = z === "4x2" ? WIDE_LIST_ROWS : LIST_ROWS;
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
        </div>
        <div className="lis-mrow lis-rov">
          {contacts.slice(0, TOP_PEOPLE).map((contact, i) => {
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
        <div className="lis-scr lis-rov">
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
