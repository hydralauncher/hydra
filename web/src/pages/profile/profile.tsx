import { ProfileContent } from "./profile-content/profile-content";
import { SkeletonTheme } from "react-loading-skeleton";
import { UserProfileContextProvider } from "@renderer/context";
import { Navigate, useLocation, useParams } from "react-router";
import cn from "classnames";
import { buildProfilePath } from "@shared";
import { useFeature } from "@renderer/hooks";
import { getCurrentUser } from "@renderer/platform";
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

export default function Profile() {
  const { userId } = useParams();
  const { isFeatureEnabled, Feature } = useFeature();

  if (userId === "me") return <OwnProfileRedirect />;

  return (
    <UserProfileContextProvider userId={userId!}>
      <SkeletonTheme baseColor="#1c1c1c" highlightColor="#444">
        <div
          className={cn("profile__wrapper", {
            "profile__wrapper--showcase": isFeatureEnabled(
              Feature.ProfileLayout
            ),
          })}
        >
          <ProfileContent />
        </div>
      </SkeletonTheme>
    </UserProfileContextProvider>
  );
}
