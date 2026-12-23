import { getSouvenirKey } from "@shared";
import type { ProfileSouvenir } from "@types";

export function mergeSouvenirsPage(
  current: ProfileSouvenir[],
  confirmedCount: number,
  page: ProfileSouvenir[],
  total: number
) {
  const confirmed = current.slice(0, confirmedCount);
  const older = current.slice(confirmedCount);
  const confirmedKeys = new Set(
    confirmed.map((souvenir) => getSouvenirKey(souvenir.id))
  );
  const pageKeys = new Set(page.map((souvenir) => getSouvenirKey(souvenir.id)));
  const isInPage = (souvenir: ProfileSouvenir) =>
    pageKeys.has(getSouvenirKey(souvenir.id));

  const added = page.filter(
    (souvenir) => !confirmedKeys.has(getSouvenirKey(souvenir.id))
  );
  const lastShared = older.findLastIndex(isInPage);
  const lastInPage = page.at(-1);
  const isPastOlder =
    confirmedCount > 0 &&
    lastInPage !== undefined &&
    !older.some((souvenir) => souvenir.id === lastInPage.id);
  const isAtEnd = confirmed.length + added.length >= total;
  const rest =
    lastShared < 0 || isPastOlder || isAtEnd
      ? []
      : older
          .slice(lastShared + 1)
          .filter(
            (souvenir) => !confirmedKeys.has(getSouvenirKey(souvenir.id))
          );

  return {
    souvenirs: [...confirmed, ...added, ...rest],
    unconfirmedCount: rest.length,
  };
}

export function refreshSouvenirs(
  previous: {
    souvenirs: ProfileSouvenir[];
    total: number;
    unconfirmedCount: number;
  },
  page: ProfileSouvenir[],
  total: number
) {
  const merged = mergeSouvenirsPage(previous.souvenirs, 0, page, total);
  const notLoadedCount = previous.total - previous.souvenirs.length;
  const isConfirmed =
    previous.unconfirmedCount === 0 &&
    merged.souvenirs.length + notLoadedCount === total;
  const souvenirs = merged.souvenirs.slice(0, Math.max(total, page.length));

  return {
    souvenirs,
    unconfirmedCount: isConfirmed ? 0 : souvenirs.length - page.length,
  };
}
