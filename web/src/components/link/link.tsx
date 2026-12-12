import { Link as ReactRouterDomLink, LinkProps } from "react-router";
import cn from "classnames";
import "./link.scss";

import { bridge } from "@renderer/platform";
export function Link({ children, to, className, ...props }: LinkProps) {
  const openExternal = (event: React.MouseEvent) => {
    event.preventDefault();
    bridge.openExternal(to as string);
  };

  if (typeof to === "string" && to.startsWith("http")) {
    return (
      <a
        href={to}
        className={cn("link", className)}
        onClick={openExternal}
        {...props}
      >
        {children}
      </a>
    );
  }

  return (
    <ReactRouterDomLink className={cn("link", className)} to={to} {...props}>
      {children}
    </ReactRouterDomLink>
  );
}
