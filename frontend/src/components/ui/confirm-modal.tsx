import { useEffect, useState } from 'react';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useConfirmStore } from '@/stores/confirm';

export default function ConfirmModal() {
  const pending = useConfirmStore((s) => s.pending);
  const respond = useConfirmStore((s) => s.respond);

  const isPrompt = pending?.options.type === 'prompt';
  const promptDefault =
    pending && pending.options.type === 'prompt' ? (pending.options.defaultValue ?? '') : '';

  const [value, setValue] = useState('');
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (pending) {
      setValue(promptDefault);
      setError(null);
    }
  }, [pending, promptDefault]);

  if (!pending) return null;

  const { options } = pending;

  const handleDismiss = () => respond(null);

  const handleSubmitPrompt = () => {
    if (options.type !== 'prompt') return;
    const validate = options.validate;
    const validationError = validate ? validate(value) : null;
    if (validationError) {
      setError(validationError);
      return;
    }
    respond(value);
  };

  return (
    <Dialog open onOpenChange={(open) => !open && handleDismiss()}>
      <DialogContent
        showCloseButton={false}
        {...(options.message ? {} : { 'aria-describedby': undefined })}
      >
        <DialogHeader>
          <DialogTitle>{options.title}</DialogTitle>
          {options.message && <DialogDescription>{options.message}</DialogDescription>}
        </DialogHeader>

        {isPrompt && options.type === 'prompt' && (
          <div className="flex flex-col gap-1">
            <Input
              autoFocus
              value={value}
              placeholder={options.placeholder}
              onChange={(e) => {
                setValue(e.target.value);
                if (error) setError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  handleSubmitPrompt();
                }
              }}
            />
            {error && <p className="text-destructive text-xs">{error}</p>}
          </div>
        )}

        <DialogFooter>
          {options.type === 'prompt' ? (
            <>
              <Button variant="outline" onClick={handleDismiss}>
                キャンセル
              </Button>
              <Button onClick={handleSubmitPrompt}>OK</Button>
            </>
          ) : (
            options.choices.map((choice) => (
              <Button
                key={choice.value}
                variant={choice.variant ?? 'default'}
                onClick={() => respond(choice.value)}
              >
                {choice.label}
              </Button>
            ))
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
