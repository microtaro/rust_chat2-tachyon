import { useEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import { RotateCcw, ZoomIn, ZoomOut } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";

import { clampImageZoom, nextImageZoom } from "./image-viewer-state";

type ImageViewerDialogProps = {
  image: { src: string; alt: string } | null;
  onOpenChange: (open: boolean) => void;
};

export function ImageViewerDialog({ image, onOpenChange }: ImageViewerDialogProps) {
  const [zoom, setZoom] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const dragRef = useRef<{ pointerId: number; x: number; y: number } | null>(null);

  useEffect(() => {
    setZoom(1);
    setOffset({ x: 0, y: 0 });
  }, [image]);

  const reset = () => {
    setZoom(1);
    setOffset({ x: 0, y: 0 });
  };

  const moveZoom = (direction: "in" | "out") => {
    setZoom((current) => nextImageZoom(current, direction));
  };

  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    event.preventDefault();
    setZoom((current) => clampImageZoom(current * Math.exp(-event.deltaY * 0.0015)));
  };

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
  };

  const handlePointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (drag?.pointerId !== event.pointerId) return;
    setOffset((current) => ({
      x: current.x + event.clientX - drag.x,
      y: current.y + event.clientY - drag.y,
    }));
    dragRef.current = { pointerId: event.pointerId, x: event.clientX, y: event.clientY };
  };

  const stopDragging = (event: PointerEvent<HTMLDivElement>) => {
    if (dragRef.current?.pointerId === event.pointerId) dragRef.current = null;
  };

  return (
    <Dialog open={image !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="h-[calc(100vh-2rem)] max-w-[calc(100vw-2rem)] grid-rows-[auto_1fr] p-4"
        aria-describedby={undefined}
      >
        <div className="flex min-w-0 items-center gap-2 pr-10">
          <DialogTitle className="min-w-0 flex-1 truncate">{image?.alt}</DialogTitle>
          <span className="text-muted-foreground w-14 text-right text-sm">
            {Math.round(zoom * 100)}%
          </span>
          <Button
            type="button"
            size="icon"
            variant="outline"
            onClick={() => moveZoom("out")}
            aria-label="縮小"
          >
            <ZoomOut className="size-4" />
          </Button>
          <Button
            type="button"
            size="icon"
            variant="outline"
            onClick={() => moveZoom("in")}
            aria-label="拡大"
          >
            <ZoomIn className="size-4" />
          </Button>
          <Button
            type="button"
            size="icon"
            variant="outline"
            onClick={reset}
            aria-label="表示をリセット"
          >
            <RotateCcw className="size-4" />
          </Button>
        </div>
        <div
          className="bg-muted/30 flex min-h-0 cursor-grab touch-none items-center justify-center overflow-hidden rounded-lg border active:cursor-grabbing"
          onWheel={handleWheel}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={stopDragging}
          onPointerCancel={stopDragging}
          aria-label="画像ビューア。ホイールで拡大縮小、ドラッグで移動"
        >
          {image && (
            <img
              src={image.src}
              alt={image.alt}
              draggable={false}
              className="max-h-full max-w-full select-none object-contain"
              style={{
                transform: `translate(${offset.x}px, ${offset.y}px) scale(${zoom})`,
              }}
            />
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
