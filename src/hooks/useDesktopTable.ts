import { useSyncExternalStore } from "react";

const TABLE_MEDIA_QUERY = "(min-width: 48rem)";

function subscribeToLayoutChange(onChange: () => void) {
  const query = window.matchMedia(TABLE_MEDIA_QUERY);
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

function isTableLayout() {
  return window.matchMedia(TABLE_MEDIA_QUERY).matches;
}

export function useDesktopTable() {
  return useSyncExternalStore(subscribeToLayoutChange, isTableLayout);
}
