import { localNotificationsSublevel } from "@main/level";
import { WindowManager } from "../window-manager";
import type { LocalNotification, LocalNotificationType } from "@types";

export class LocalNotificationManager {
  private static generateId(): string {
    return Array.from(crypto.getRandomValues(new Uint8Array(8)), (byte) =>
      byte.toString(16).padStart(2, "0")
    ).join("");
  }

  static async createNotification(
    type: LocalNotificationType,
    title: string,
    description: string,
    options?: {
      pictureUrl?: string | null;
      url?: string | null;
    }
  ): Promise<LocalNotification> {
    const id = this.generateId();
    const notification: LocalNotification = {
      id,
      type,
      title,
      description,
      pictureUrl: options?.pictureUrl ?? null,
      url: options?.url ?? null,
      isRead: false,
      createdAt: new Date().toISOString(),
    };

    await localNotificationsSublevel.put(id, notification);

    // Notify renderer about new notification
    if (WindowManager.mainWindow) {
      WindowManager.mainWindow.webContents.send(
        "on-local-notification-created",
        notification
      );
    }

    return notification;
  }

  static async getNotifications(): Promise<LocalNotification[]> {
    const notifications: LocalNotification[] = [];

    for (const [, value] of await localNotificationsSublevel.iterator().all()) {
      notifications.push(value);
    }

    // Sort by createdAt descending
    return notifications.sort(
      (a, b) =>
        new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
    );
  }

  static async getUnreadCount(): Promise<number> {
    let count = 0;

    for (const [, value] of await localNotificationsSublevel.iterator().all()) {
      if (!value.isRead) {
        count++;
      }
    }

    return count;
  }

  static async markAsRead(id: string): Promise<void> {
    const notification = await localNotificationsSublevel.get(id);
    if (notification) {
      notification.isRead = true;
      await localNotificationsSublevel.put(id, notification);
    }
  }

  static async markAsUnread(id: string): Promise<void> {
    const notification = await localNotificationsSublevel.get(id);
    if (notification) {
      notification.isRead = false;
      await localNotificationsSublevel.put(id, notification);
    }
  }

  static async markAllAsRead(): Promise<void> {
    const batch = localNotificationsSublevel.batch();

    for (const [key, value] of await localNotificationsSublevel
      .iterator()
      .all()) {
      if (!value.isRead) {
        value.isRead = true;
        batch.put(key, value);
      }
    }

    await batch.write();
  }

  static async deleteNotification(id: string): Promise<void> {
    await localNotificationsSublevel.del(id);
  }

  static async clearAll(): Promise<void> {
    await localNotificationsSublevel.clear();
  }
}
