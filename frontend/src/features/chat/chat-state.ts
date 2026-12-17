import type { ChatMessage } from "./types";

export type ChatState = {
  messages: ChatMessage[];
  pending: boolean;
};

export type ChatAction =
  | { type: "send-started"; message: ChatMessage }
  | { type: "send-succeeded"; message: ChatMessage }
  | { type: "stream-delta"; id: string; delta: string }
  | { type: "stream-finished" }
  | { type: "send-failed" }
  | { type: "remove-image"; id: string }
  | { type: "clear" };

export const initialChatState: ChatState = { messages: [], pending: false };

export function chatReducer(state: ChatState, action: ChatAction): ChatState {
  switch (action.type) {
    case "send-started":
      return { messages: [...state.messages, action.message], pending: true };
    case "send-succeeded":
      return { messages: [...state.messages, action.message], pending: false };
    case "stream-delta": {
      const index = state.messages.findIndex((message) => message.id === action.id);
      if (index < 0) {
        return {
          ...state,
          messages: [
            ...state.messages,
            { id: action.id, role: "assistant", content: action.delta },
          ],
        };
      }
      return {
        ...state,
        messages: state.messages.map((message, messageIndex) =>
          messageIndex === index
            ? { ...message, content: message.content + action.delta }
            : message,
        ),
      };
    }
    case "stream-finished":
      return { ...state, pending: false };
    case "send-failed":
      return { ...state, pending: false };
    case "remove-image":
      return {
        ...state,
        messages: state.messages.map((message) =>
          message.id === action.id
            ? { ...message, image_data_url: undefined, image_name: undefined }
            : message,
        ),
      };
    case "clear":
      return initialChatState;
  }
}
