import type { ReactNode } from "react";
import { motion } from "framer-motion";
import cn from "classnames";
import { useReducedMotion } from "@renderer/hooks";
import "./showcase.scss";

const SLIDE_OFFSET_PX = 10;
const SLIDE_SECONDS = 0.2;
const EXIT_SECONDS = 0.12;

interface TabPanelProps {
  variant?: "default" | "missions";
  children: ReactNode;
}

export function TabPanel({
  variant = "default",
  children,
}: Readonly<TabPanelProps>) {
  const isMotionReduced = useReducedMotion();
  const offset = isMotionReduced ? 0 : SLIDE_OFFSET_PX;

  return (
    <motion.div
      className={cn("showcase-tab", {
        "showcase-tab--missions": variant === "missions",
      })}
      initial={isMotionReduced ? false : { opacity: 0, x: -offset }}
      animate={{ opacity: 1, x: 0 }}
      exit={{
        opacity: 0,
        x: offset,
        transition: { duration: isMotionReduced ? 0 : EXIT_SECONDS },
      }}
      transition={{ duration: isMotionReduced ? 0 : SLIDE_SECONDS }}
    >
      {children}
    </motion.div>
  );
}
