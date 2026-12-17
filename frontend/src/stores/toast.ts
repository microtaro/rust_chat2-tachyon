import { create } from 'zustand';
import { toast } from 'sonner';

type ToastState = {
  show: (message: string) => void;
};

export const useToastStore = create<ToastState>(() => ({
  show: (message) => {
    toast(message, { duration: 2000 });
  },
}));
