import assert from "node:assert/strict";
import { describe, it } from "node:test";

import {
  getGroupedSouvenirErrorCode,
  getGroupedSouvenirFailure,
  isGroupedSouvenirConflict,
  isGroupedSouvenirNetworkFailure,
  isMissingGroupedSouvenirScreenshot,
  isRejectedGroupedSouvenirRequest,
  isTerminalGroupedSouvenirError,
  SOUVENIR_LIMIT_ERROR_CODE,
  SOUVENIR_UPLOAD_CAPACITY_ERROR_CODE,
} from "./grouped-souvenir-retry-policy.js";

const axiosError = (status: number, data: Record<string, unknown> = {}) => ({
  isAxiosError: true,
  response: { status, data },
});

const souvenirConflict = (reason: string) =>
  axiosError(409, {
    message: "achievements/souvenir-conflict",
    clientId: "client-1",
    reason,
  });

describe("grouped souvenir retry policy", () => {
  it("stops missing-game errors without requiring clientId", () => {
    for (const message of [
      "achievements/souvenir-not-found",
      "game/not-found",
    ]) {
      for (const stage of ["authorization", "synchronization"] as const) {
        const error = axiosError(404, { message });
        assert.deepEqual(getGroupedSouvenirFailure(error, "client-1", stage), {
          code: message,
          action: "terminal",
        });
        assert.equal(isTerminalGroupedSouvenirError(error, "client-1"), true);
      }
    }
  });

  it("pauses subscription failures without discarding the screenshot", () => {
    const message = "subscription/active-subscription-required";
    for (const stage of ["authorization", "synchronization"] as const) {
      const error = axiosError(400, { message });
      assert.deepEqual(getGroupedSouvenirFailure(error, "client-1", stage), {
        code: message,
        action: "pause",
      });
      assert.equal(isTerminalGroupedSouvenirError(error, "client-1"), false);
    }
  });

  it("does not stop or pause a different client's souvenir", () => {
    for (const message of [
      "achievements/souvenir-not-found",
      "game/not-found",
      "subscription/active-subscription-required",
    ]) {
      assert.equal(
        getGroupedSouvenirFailure(
          axiosError(404, {
            message,
            clientId: "client-2",
          }),
          "client-1",
          "authorization"
        ).action,
        "retry"
      );
    }
  });

  it("abandons every souvenir conflict for this client at any stage", () => {
    for (const reason of [
      "reservation_not_found",
      "reservation_mismatch",
      "image_key_in_use",
      "achievement_not_found",
      "achievement_already_assigned",
      "souvenir_payload_mismatch",
      "concurrent_update",
    ]) {
      for (const stage of ["authorization", "synchronization"] as const) {
        const error = souvenirConflict(reason);
        assert.deepEqual(getGroupedSouvenirFailure(error, "client-1", stage), {
          code: reason,
          action: "abandon",
        });
        assert.equal(isGroupedSouvenirConflict(error), true);
        assert.equal(isTerminalGroupedSouvenirError(error, "client-1"), true);
      }
    }
  });

  it("abandons a souvenir conflict that carries no reason", () => {
    const error = axiosError(409, {
      message: "achievements/souvenir-conflict",
      clientId: "client-1",
    });
    assert.deepEqual(
      getGroupedSouvenirFailure(error, "client-1", "synchronization"),
      { code: "achievements/souvenir-conflict", action: "abandon" }
    );
  });

  it("keeps retrying a souvenir conflict reported for another client", () => {
    assert.equal(
      getGroupedSouvenirFailure(
        axiosError(409, {
          message: "achievements/souvenir-conflict",
          clientId: "client-2",
          reason: "image_key_in_use",
        }),
        "client-1",
        "synchronization"
      ).action,
      "retry"
    );
    assert.equal(isGroupedSouvenirConflict(axiosError(409)), false);
  });

  it("waits for upload capacity only on the quota error", () => {
    for (const stage of ["authorization", "synchronization"] as const) {
      assert.deepEqual(
        getGroupedSouvenirFailure(
          axiosError(429, { message: SOUVENIR_UPLOAD_CAPACITY_ERROR_CODE }),
          "client-1",
          stage
        ),
        {
          code: SOUVENIR_UPLOAD_CAPACITY_ERROR_CODE,
          action: "wait_for_capacity",
        }
      );
    }
    assert.equal(
      getGroupedSouvenirFailure(
        axiosError(429, {
          message: "achievements/souvenir-upload-rate-limited",
        }),
        "client-1",
        "authorization"
      ).action,
      "retry"
    );
    assert.equal(
      isRejectedGroupedSouvenirRequest(
        axiosError(429, { message: SOUVENIR_UPLOAD_CAPACITY_ERROR_CODE })
      ),
      false
    );
  });

  it("recognizes a direct reservation mismatch from authorization", () => {
    assert.deepEqual(
      getGroupedSouvenirFailure(
        axiosError(409, {
          message: "reservation_mismatch",
          clientId: "client-1",
        }),
        "client-1",
        "authorization"
      ),
      {
        code: "reservation_mismatch",
        action: "rotate_id_and_reupload",
      }
    );
  });

  it("maps upload lifecycle errors to their recovery actions", () => {
    const expectations = {
      "achievements/souvenir-upload-deleted": "rotate_id_and_reupload",
      "achievements/souvenir-upload-expired": "reauthorize_same_id",
      "achievements/souvenir-upload-length-mismatch": "rotate_id_and_reupload",
      "achievements/souvenir-upload-incomplete": "retry",
    } as const;

    for (const [message, action] of Object.entries(expectations)) {
      assert.deepEqual(
        getGroupedSouvenirFailure(
          axiosError(message.endsWith("incomplete") ? 503 : 409, {
            message,
            clientId: "client-1",
          }),
          "client-1",
          "synchronization"
        ),
        { code: message, action }
      );
    }
  });

  it("abandons souvenirs when the collection limit is reached", () => {
    for (const stage of ["authorization", "synchronization"] as const) {
      assert.deepEqual(
        getGroupedSouvenirFailure(
          axiosError(400, { message: SOUVENIR_LIMIT_ERROR_CODE }),
          "client-1",
          stage
        ),
        { code: SOUVENIR_LIMIT_ERROR_CODE, action: "abandon" }
      );
    }
  });

  it("does not apply another client's failure to the pending souvenir", () => {
    assert.deepEqual(
      getGroupedSouvenirFailure(
        axiosError(409, {
          message: "achievements/souvenir-upload-deleted",
          clientId: "client-2",
        }),
        "client-1",
        "synchronization"
      ),
      {
        code: "achievements/souvenir-upload-deleted",
        action: "retry",
      }
    );
  });

  it("abandons unknown conflicts so achievements can sync separately", () => {
    const error = axiosError(409, {
      message: "achievements/souvenir-conflict",
      clientId: "client-1",
      reason: "future_conflict",
    });

    assert.equal(isTerminalGroupedSouvenirError(error, "client-1"), true);
    assert.deepEqual(
      getGroupedSouvenirFailure(error, "client-1", "synchronization"),
      { code: "future_conflict", action: "abandon" }
    );
  });

  it("identifies when the local screenshot no longer exists", () => {
    const error = Object.assign(new Error("Screenshot not found"), {
      code: "ENOENT",
    });

    assert.equal(isMissingGroupedSouvenirScreenshot(error), true);
    assert.equal(
      getGroupedSouvenirErrorCode(error),
      "souvenir_screenshot_missing"
    );
  });

  it("keeps request-level and transient failures retryable", () => {
    for (const status of [404, 422, 429, 503]) {
      assert.equal(
        getGroupedSouvenirFailure(
          axiosError(status),
          "client-1",
          "synchronization"
        ).action,
        "retry"
      );
    }
  });

  it("counts only definitive client rejections toward the retry cap", () => {
    for (const status of [400, 403, 404, 409, 422]) {
      assert.equal(isRejectedGroupedSouvenirRequest(axiosError(status)), true);
    }
    for (const status of [401, 408, 429, 500, 503]) {
      assert.equal(isRejectedGroupedSouvenirRequest(axiosError(status)), false);
    }
    assert.equal(
      isRejectedGroupedSouvenirRequest({ isAxiosError: true }),
      false
    );
    assert.equal(isRejectedGroupedSouvenirRequest(new Error("busy")), false);
  });

  it("treats only requests without a response as network failures", () => {
    assert.equal(isGroupedSouvenirNetworkFailure({ isAxiosError: true }), true);
    assert.equal(isGroupedSouvenirNetworkFailure(axiosError(503)), false);
    assert.equal(
      isGroupedSouvenirNetworkFailure(new Error("missing acknowledgement")),
      false
    );
  });
});
