const BASE_TITLE = "Hydra";

let pageTitle: string | null = null;
let unreadCount = 0;

const render = () => {
  const title = pageTitle ? `${pageTitle} · ${BASE_TITLE}` : BASE_TITLE;
  document.title = unreadCount > 0 ? `(${unreadCount}) ${title}` : title;
};

/**
 * The tab title is "<page> · Hydra", with the unread chat count in front
 * like the desktop taskbar badge: "(3) Red Dead Redemption 2 · Hydra".
 */
export const documentTitle = {
  setPage(title: string | null) {
    pageTitle = title?.trim() || null;
    render();
  },

  setUnreadCount(count: number) {
    unreadCount = Math.max(0, count);
    render();
  },
};
