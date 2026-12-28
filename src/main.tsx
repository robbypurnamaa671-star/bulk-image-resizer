import { createRoot } from "react-dom/client";
import { App } from "./App";
import { init, toast } from "./lib/store";
import "./index.css";

createRoot(document.getElementById("root")!).render(<App />);
init().catch((e) => toast(`Startup failed: ${e}`, true));
