import { useId } from "react";
import { useTranslation } from "react-i18next";
import { BIO_MAX, flattenBio } from "../edit-profile-modal/edit-profile-model";
import { useProfileDraft } from "./profile-draft";
import "./profile-edit.scss";

export function ProfileHeroFields() {
  const { t } = useTranslation("user_profile");
  const { name, bio, nameError, isSaving, change } = useProfileDraft();
  const errorId = useId();

  return (
    <>
      <input
        type="text"
        className="profile-edit__name"
        value={name}
        aria-label={t("display_name")}
        aria-invalid={nameError !== null}
        aria-describedby={nameError ? errorId : undefined}
        autoComplete="off"
        spellCheck={false}
        disabled={isSaving}
        onChange={(event) => change({ name: event.target.value })}
      />
      {nameError && (
        <p id={errorId} className="profile-edit__error" role="alert">
          {nameError}
        </p>
      )}
      <textarea
        className="profile-edit__bio"
        value={bio}
        rows={2}
        maxLength={BIO_MAX}
        placeholder={t("edit_profile_bio_placeholder")}
        aria-label={t("edit_profile_bio")}
        disabled={isSaving}
        onChange={(event) => change({ bio: flattenBio(event.target.value) })}
      />
    </>
  );
}
