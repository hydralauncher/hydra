import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type RefObject,
} from "react";
import { useTranslation } from "react-i18next";
import { FileDirectoryIcon } from "@primer/octicons-react";
import "./library-collections.scss";

const NAME_MAX_LENGTH = 60;

interface LibraryCollectionEditorProps {
  inputRef: RefObject<HTMLInputElement | null>;
  initialName: string;
  isDraft?: boolean;
  onSubmit: (name: string) => Promise<string | null>;
  onLeave: () => void;
}

export function LibraryCollectionEditor({
  inputRef,
  initialName,
  isDraft = false,
  onSubmit,
  onLeave,
}: Readonly<LibraryCollectionEditorProps>) {
  const { t } = useTranslation("sidebar");
  const [name, setName] = useState(initialName);
  const [error, setError] = useState<string | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const isMounted = useRef(true);

  useEffect(() => {
    isMounted.current = true;
    const input = inputRef.current;
    input?.focus();
    if (isDraft)
      input?.setSelectionRange(input.value.length, input.value.length);
    else input?.select();
    return () => {
      isMounted.current = false;
    };
  }, [inputRef, isDraft]);

  useEffect(() => {
    if (error && !isSaving) inputRef.current?.focus();
  }, [error, inputRef, isSaving]);

  const submit = async () => {
    if (isSaving) return;
    setError(null);
    setIsSaving(true);
    const nextError = await onSubmit(name.trim());
    if (!isMounted.current) return;
    setIsSaving(false);
    setError(nextError);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.nativeEvent.isComposing) return;
    if (event.key === "Enter") {
      event.preventDefault();
      void submit();
    } else if (event.key === "Tab") {
      event.preventDefault();
      onLeave();
    }
  };

  return (
    <div className="library-collection-editor">
      <div className="library-collection-editor__row">
        <FileDirectoryIcon size={16} />
        <input
          ref={inputRef}
          className="library-collection-editor__input"
          type="text"
          value={name}
          maxLength={NAME_MAX_LENGTH}
          disabled={isSaving}
          placeholder={t("collection_name_placeholder")}
          aria-label={t("collection_name")}
          aria-invalid={error !== null}
          onChange={(event) => {
            setName(event.target.value);
            setError(null);
          }}
          onKeyDown={handleKeyDown}
        />
      </div>
      {error && (
        <p className="library-collection-editor__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
