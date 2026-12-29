// Undo and redo. Each change made in the app records how to take it back and how to make it again.

export interface Step {
  /** About the open file, so it is dropped when another one is opened. */
  file: boolean;
  back(): Promise<unknown>;
  forth(): Promise<unknown>;
}

const MOST = 100;

export class History {
  private done: Step[] = [];
  private undone: Step[] = [];
  private busy = false;

  /** `changed` redraws the buttons; `failed` says what went wrong. */
  constructor(private changed: () => void, private failed: (error: unknown) => void) {}

  get canUndo() {
    return this.done.length > 0;
  }

  get canRedo() {
    return this.undone.length > 0;
  }

  add(step: Step) {
    this.done.push(step);
    if (this.done.length > MOST) this.done.shift();
    this.undone = [];
    this.changed();
  }

  undo() {
    return this.move(this.done, this.undone, (step) => step.back());
  }

  redo() {
    return this.move(this.undone, this.done, (step) => step.forth());
  }

  forgetFile() {
    this.done = this.done.filter((s) => !s.file);
    this.undone = this.undone.filter((s) => !s.file);
    this.changed();
  }

  /** One at a time: a second press while the first is still working is ignored. */
  private async move(from: Step[], to: Step[], run: (step: Step) => Promise<unknown>) {
    const step = from[from.length - 1];
    if (!step || this.busy) return;
    this.busy = true;
    try {
      await run(step);
      from.pop();
      to.push(step);
    } catch (e) {
      this.failed(e);
    } finally {
      this.busy = false;
      this.changed();
    }
  }
}
