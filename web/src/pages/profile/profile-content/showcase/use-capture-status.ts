import { useEffect, useState } from "react";

export type CaptureStatus = "absent" | "loading" | "failed" | "ready";

export function useCaptureStatus(status: CaptureStatus, key: string) {
  const [failedKey, setFailedKey] = useState<string | null>(null);

  useEffect(() => {
    if (status === "failed") setFailedKey(key);
    else if (status === "ready") setFailedKey(null);
  }, [key, status]);

  return status === "loading" && failedKey === key ? "failed" : status;
}
