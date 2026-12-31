import { logger } from "@renderer/logger";
import { bridge } from "@renderer/platform";
import type { FriendPresenceSync, UserFriend } from "@types";

export const FRIENDS_PAGE_SIZE = 100;
const MAX_PAGES = 5;

const FRIENDS_QUERY = "shop=steam&shop=epic&shop=launchbox";
const PRESENCE_LEAD_MS = 45_000;

export interface WidgetFriend {
  id: string;
  displayName: string;
  profileImageUrl: string | null;
  currentGame: { title: string; iconUrl: string | null } | null;
  isOnline?: boolean;
}

export interface FriendsData {
  total: number;
  online: number | null;
  friends: WidgetFriend[];
}

type RawFriend = Pick<
  UserFriend,
  "id" | "displayName" | "profileImageUrl" | "isOnline"
> & { currentGame?: WidgetFriend["currentGame"] };

interface RawFriendsPage {
  totalFriends: number;
  onlineFriends?: number;
  friends?: RawFriend[];
}

interface FriendsPageRequest {
  userId: string;
  isMe: boolean;
  skip: number;
  take: number;
  signal?: AbortSignal;
}

export const readFriends = (
  friends: readonly RawFriend[],
  isMe: boolean
): WidgetFriend[] =>
  friends.map((friend) => ({
    id: friend.id,
    displayName: friend.displayName,
    profileImageUrl: friend.profileImageUrl,
    currentGame: friend.currentGame ?? null,
    isOnline: isMe ? friend.isOnline : undefined,
  }));

export const joinFriends = (
  current: readonly WidgetFriend[],
  added: readonly WidgetFriend[]
): WidgetFriend[] => {
  const known = new Set(current.map((friend) => friend.id));
  return [...current, ...added.filter((friend) => !known.has(friend.id))];
};

export const onlineFirst = (friends: readonly WidgetFriend[]) => [
  ...friends.filter((friend) => friend.isOnline),
  ...friends.filter((friend) => !friend.isOnline),
];

export function applyPresence(
  data: FriendsData,
  { friendId, isOnline }: FriendPresenceSync
): FriendsData {
  const before = data.friends.find((friend) => friend.id === friendId);
  if (!before || before.isOnline === isOnline) return data;
  const isCounted = data.online !== null && before.isOnline !== undefined;
  const step = isOnline ? 1 : -1;
  return {
    ...data,
    online: isCounted ? Math.max(0, (data.online ?? 0) + step) : data.online,
    friends: data.friends.map((friend) =>
      friend === before
        ? {
            ...friend,
            isOnline,
            currentGame: isOnline ? friend.currentGame : null,
          }
        : friend
    ),
  };
}

const recentPresence = new Map<string, { at: number; isOnline: boolean }>();

bridge.onFriendPresence(({ friendId, isOnline }) => {
  recentPresence.set(friendId, { at: Date.now(), isOnline });
});

export const withRecentPresence = (data: FriendsData) => {
  let next = data;
  for (const [friendId, { at, isOnline }] of recentPresence) {
    if (Date.now() - at > PRESENCE_LEAD_MS) recentPresence.delete(friendId);
    else next = applyPresence(next, { friendId, isOnline });
  }
  return next;
};

export async function requestFriends({
  userId,
  isMe,
  skip,
  take,
  signal,
}: FriendsPageRequest): Promise<FriendsData> {
  const path = isMe ? "/profile/friends" : `/users/${userId}/friends`;
  const page = await bridge.hydraApi.get<RawFriendsPage>(
    `${path}?${FRIENDS_QUERY}`,
    { params: { take, skip }, needsAuth: isMe, signal }
  );
  if (typeof page?.totalFriends !== "number") {
    throw new Error("friends page is missing its total");
  }
  const data: FriendsData = {
    total: page.totalFriends,
    online: isMe ? (page.onlineFriends ?? null) : null,
    friends: readFriends(page.friends ?? [], isMe),
  };
  return isMe ? withRecentPresence(data) : data;
}

const countOnline = (friends: readonly WidgetFriend[]) =>
  friends.filter((friend) => friend.isOnline).length;

export async function requestOwnFriends(
  userId: string,
  wanted: number
): Promise<FriendsData> {
  const page = (index: number) =>
    requestFriends({
      userId,
      isMe: true,
      take: FRIENDS_PAGE_SIZE,
      skip: index * FRIENDS_PAGE_SIZE,
    });
  const data = await page(0);
  const wantedOnline = Math.min(wanted, data.online ?? 0);
  for (let index = 1; index < MAX_PAGES; index += 1) {
    if (index * FRIENDS_PAGE_SIZE >= data.total) break;
    if (countOnline(data.friends) >= wantedOnline) break;
    try {
      data.friends = joinFriends(data.friends, (await page(index)).friends);
    } catch (error) {
      logger.error("Failed to fetch more friends", error);
      break;
    }
  }
  return data;
}
