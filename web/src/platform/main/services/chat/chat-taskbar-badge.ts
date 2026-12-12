import { documentTitle } from "@renderer/helpers/document-title";

/** The desktop taskbar overlay, as an unread count in the tab title. */
export class ChatTaskbarBadge {
  static async setCount(count: number) {
    documentTitle.setUnreadCount(count);
  }

  static clear() {
    documentTitle.setUnreadCount(0);
  }
}
