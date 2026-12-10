import { CommandPalette } from "./components/CommandPalette";
import { FloatingPill } from "./components/FloatingPill";

export function App() {
  const params = new URLSearchParams(window.location.search);
  const view = params.get("view") ?? "pill";

  return view === "palette" ? <CommandPalette /> : <FloatingPill />;
}

export default App;
