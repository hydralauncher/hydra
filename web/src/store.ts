import { configureStore } from "@reduxjs/toolkit";
import {
  windowSlice,
  librarySlice,
  userPreferencesSlice,
  toastSlice,
  userDetailsSlice,
  subscriptionSlice,
  catalogueSearchSlice,
  collectionsSlice,
  gamificationSlice,
  gameRunningSlice,
} from "@renderer/features";

export const store = configureStore({
  reducer: {
    window: windowSlice.reducer,
    library: librarySlice.reducer,
    userPreferences: userPreferencesSlice.reducer,
    toast: toastSlice.reducer,
    userDetails: userDetailsSlice.reducer,
    subscription: subscriptionSlice.reducer,
    catalogueSearch: catalogueSearchSlice.reducer,
    collections: collectionsSlice.reducer,
    gamification: gamificationSlice.reducer,
    // Always empty in the browser: no game runs here. Kept so shared views
    // that show a running game keep their shape.
    gameRunning: gameRunningSlice.reducer,
  },
});

export type AppStore = typeof store;
export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;
