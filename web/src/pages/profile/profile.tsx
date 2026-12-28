import { ProfileContent } from "./profile-content/profile-content";
import { useMemo, type DragEvent } from "react";
import { SkeletonTheme } from "react-loading-skeleton";
import { UserProfileContextProvider } from "@renderer/context";
import { Navigate, useLocation, useParams } from "react-router";
import cn from "classnames";
import { buildProfilePath } from "@shared";
import { useFeature } from "@renderer/hooks";
import { getCurrentUser } from "@renderer/platform";
import { BackgroundDraftProvider } from "./profile-background/background-draft";
import { ProfileScrollbar } from "./profile-scrollbar/profile-scrollbar";
import {
  ProfileVisitContext,
  startProfileVisit,
} from "./profile-widgets/widgets/profile-visit";
import "./profile.scss";

/** `/profile/me/...` points at the signed-in viewer's own profile. */
function OwnProfileRedirect() {
  const { pathname, search, hash } = useLocation();
  const user = getCurrentUser();
  if (!user) return <Navigate to="/" replace />;

  const path = pathname.replace(
    /^\/profile\/me(?=\/|$)/,
    buildProfilePath(user.id)
  );
  return <Navigate to={`${path}${search}${hash}`} replace />;
}

const preventNativeDrag = (event: DragEvent) => {
  if (
    event.target instanceof Element &&
    !event.target.closest("[draggable='true']")
  ) {
    event.preventDefault();
  }
};

export default function Profile() {
  const { userId } = useParams();
  const { isFeatureEnabled, Feature } = useFeature();
  // A new profile is a new visit.
  const visit = useMemo(startProfileVisit, [userId]);
  const isShowcase = isFeatureEnabled(Feature.ProfileLayout);

  if (userId === "me") return <OwnProfileRedirect />;

  return (
    <UserProfileContextProvider userId={userId!}>
      <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
        <div
          className={cn("profile__wrapper", {
            "profile__wrapper--showcase": isShowcase,
          })}
          onDragStart={isShowcase ? preventNativeDrag : undefined}
        >
          <ProfileVisitContext.Provider value={visit}>
            <BackgroundDraftProvider>
              <ProfileContent />
            </BackgroundDraftProvider>
          </ProfileVisitContext.Provider>
          {isShowcase && <ProfileScrollbar />}
        </div>
      </SkeletonTheme>
    </UserProfileContextProvider>
  );
}
