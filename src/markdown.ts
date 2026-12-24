import MarkdownIt from "markdown-it";
import { Html } from "./format.ts";

// Comments can come from somebody else's repository. So HTML in them stays text, nothing is loaded for them, and a link
// goes only where a browser or a mail program takes over: input.ts opens it there.
const md = new MarkdownIt({ html: false, breaks: true, linkify: true }).disable("image");
md.validateLink = (url) => /^(https|mailto):/i.test(url);

export const markdown = (text: string) => new Html(md.render(text));
