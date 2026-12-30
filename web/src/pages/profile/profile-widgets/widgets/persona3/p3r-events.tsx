import { dayOrder, shortDate } from "./p3r-data";
import { useP3R, type P3RView } from "./p3r-kit";
import type { EventRow } from "./p3r-text";

export const eventsOn = (view: P3RView, month: number, day: number) => {
  const order = dayOrder(month, day);
  return view.text.events.filter(
    ([m1, d1, m2, d2]) => order >= dayOrder(m1, d1) && order <= dayOrder(m2, d2)
  );
};

export const eventName = (view: P3RView, event: EventRow) =>
  view.pt ? event[5] : event[4];

export const eventDates = (view: P3RView, [m1, d1, m2, d2]: EventRow) =>
  m1 === m2 && d1 === d2
    ? shortDate(view, m1, d1)
    : `${shortDate(view, m1, d1)}–${shortDate(view, m2, d2)}`;

export function EventList({ events }: Readonly<{ events: EventRow[] }>) {
  const view = useP3R();
  return (
    <>
      {events.map((event) => (
        <div key={`${event[0]}-${event[1]}-${event[4]}`} className="k4v">
          <em>{eventDates(view, event)}</em>
          <b>{eventName(view, event)}</b>
        </div>
      ))}
    </>
  );
}
