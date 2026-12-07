import { useEffect, useRef } from "react";

interface CancelEventDialogProps {
  /** The cancellation is on its way: neither button answers. */
  busy: boolean;
  onConfirm: () => void;
  onClose: () => void;
}

/** Asks before cancelling an event, which cannot be undone. */
export function CancelEventDialog({ busy, onConfirm, onClose }: CancelEventDialogProps) {
  const back = useRef<HTMLButtonElement>(null);

  // The safe choice takes the focus, which returns to where it was afterwards.
  useEffect(() => {
    const previous = document.activeElement;
    back.current?.focus();
    return () => {
      if (previous instanceof HTMLElement) {
        previous.focus();
      }
    };
  }, []);

  useEffect(() => {
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key === "Escape" && !busy) {
        onClose();
      }
    }
    document.addEventListener("keydown", closeOnEscape);
    return () => document.removeEventListener("keydown", closeOnEscape);
  }, [busy, onClose]);

  return (
    <div className="dialog-backdrop">
      <div
        className="dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Cancelar evento"
        aria-describedby="cancel-event-warning"
      >
        <p id="cancel-event-warning">
          Cancelar é irreversível: o evento sai da venda e os ingressos serão estornados ou
          cancelados. Confirmar?
        </p>
        <div className="actions">
          <button type="button" className="danger" disabled={busy} onClick={onConfirm}>
            Confirmar
          </button>
          <button type="button" className="secondary" ref={back} disabled={busy} onClick={onClose}>
            Voltar
          </button>
        </div>
      </div>
    </div>
  );
}
