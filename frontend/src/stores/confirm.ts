import { create } from 'zustand';

export type ConfirmChoice = {
  label: string;
  value: string;
  variant?: 'default' | 'destructive' | 'outline' | 'ghost';
};

export type ConfirmAskOptions =
  | {
      type?: 'confirm';
      title: string;
      message?: string;
      choices: ConfirmChoice[];
    }
  | {
      type: 'prompt';
      title: string;
      message?: string;
      defaultValue?: string;
      placeholder?: string;
      validate?: (value: string) => string | null;
    };

type Pending = {
  options: ConfirmAskOptions;
  resolve: (value: string | null) => void;
};

type ConfirmState = {
  pending: Pending | null;
  ask: (options: ConfirmAskOptions) => Promise<string | null>;
  respond: (value: string | null) => void;
};

export const useConfirmStore = create<ConfirmState>((set, get) => ({
  pending: null,

  ask: (options) =>
    new Promise<string | null>((resolve) => {
      set({ pending: { options, resolve } });
    }),

  respond: (value) => {
    const pending = get().pending;
    if (!pending) return;
    pending.resolve(value);
    set({ pending: null });
  },
}));
