import type { FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { CopyIcon, PersonAddIcon } from "@primer/octicons-react";
import { Button } from "@renderer/components";
import type { useAddFriend } from "../../profile-content/use-add-friend";

interface AddFriendBarProps {
  adding: ReturnType<typeof useAddFriend>;
}

export function AddFriendBar({ adding }: Readonly<AddFriendBarProps>) {
  const { t } = useTranslation("user_profile");
  const {
    myCode,
    friendCode,
    isAddingFriend,
    changeFriendCode,
    copyMyCode,
    addFriend,
    seeProfile,
  } = adding;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    addFriend();
  };

  return (
    <section className="friends-dialog__add">
      <h4 className="profile-dialog__heading">{t("add_friends")}</h4>
      <form className="friends-dialog__add-form" onSubmit={submit}>
        <label className="friends-dialog__search friends-dialog__code-field">
          <PersonAddIcon size={16} />
          <input
            type="text"
            autoComplete="off"
            spellCheck={false}
            value={friendCode}
            placeholder={t("friend_code")}
            aria-label={t("friend_code")}
            onChange={(event) => changeFriendCode(event.target.value)}
          />
        </label>
        <Button
          type="button"
          theme="outline"
          data-track="friend_profile"
          disabled={isAddingFriend}
          onClick={seeProfile}
        >
          {t("see_profile")}
        </Button>
        <Button
          type="submit"
          data-track="friend_request_send"
          disabled={isAddingFriend}
        >
          {isAddingFriend ? t("sending") : t("add")}
        </Button>
      </form>
      {myCode && (
        <p className="friends-dialog__my-code">
          {t("your_friend_code")} <b>{myCode}</b>
          <button
            type="button"
            data-track="profile_copy_code"
            title={t("copy_friend_code")}
            aria-label={t("copy_friend_code")}
            onClick={copyMyCode}
          >
            <CopyIcon size={14} />
          </button>
        </p>
      )}
    </section>
  );
}
