import { Button } from "../../components/ui/button.tsx";
import { monthDay } from "../../dates.ts";
import { about, exact } from "../../money.ts";
import { ToCalendar } from "../../parts/Shell.tsx";
import { Typed, written } from "../../parts/Typed.tsx";
import { Box, Row, useMoney } from "./parts.tsx";

const every = { month: "a month", year: "a year", once: "once" };

export const Bills = () => {
  const { view, act } = useMoney();
  const save = (id: number | null, before: string) => (text: string) => act({ bill: { id, text } }, written(before, text));
  const cards = view.accounts.filter((a) => a.kind === "card" && a.minimum > 0);
  return (
    <div className="grid shrink-0 gap-4 pb-6">
      {view.repeats.length > 0 && (
        <Box title="Found in statements">
          {view.repeats.map((r) => (
            <div
              key={r.key}
              className="flex min-h-[53px] items-center gap-2 border-t border-line phone:flex-wrap phone:py-2.5 phone:[&>button]:flex-1"
            >
              <span className="min-w-0 flex-1 truncate font-semibold phone:basis-full">{r.text}</span>
              <Button size="small" onClick={() => void act({ not_a_bill: r.key }, "Not a bill")}>
                Not a bill
              </Button>
              <Button size="small" variant="solid" onClick={() => void act({ bill: { id: null, text: r.text } }, `${r.text} added`)}>
                Add
              </Button>
            </div>
          ))}
        </Box>
      )}
      <Box title="Bills" side={<ToCalendar />}>
        {view.bills.map((b) => (
          <div key={b.id} className="flex min-h-[54px] items-center gap-4 border-t border-line">
            <div className="min-w-0 flex-1">
              <Typed
                text={b.text}
                name="Bill"
                empty="Name, amount and day"
                save={save(b.id, b.text)}
                className="block h-[25px] phone:relative phone:-mt-2.5 phone:-mb-[9px] phone:h-11"
              />
              <span className={`block text-[14px] leading-[19px] ${b.cents && b.next ? "text-mid" : "text-alert"}`}>
                {!b.cents ? "Needs an amount" : b.next ? `Next ${monthDay(b.next)}` : b.every === "once" ? "Over" : "Needs a day"}
              </span>
            </div>
            <span className="font-semibold">{b.cents !== null && `${exact(b.cents)} ${every[b.every]}`}</span>
          </div>
        ))}
        <div key={`new ${view.bills.length}`} className="flex h-[45px] border-t border-line">
          <Typed text="" name="Bill" empty="Name, amount and day" save={save(null, "")} />
        </div>
        <Row name="Total" strong>
          {about(view.monthly_bills)} a month, {about(view.monthly_bills * 12)} a year
        </Row>
      </Box>
      {cards.length > 0 && (
        <Box title="Card minimums">
          {cards.map((c) => (
            <Row key={c.id} name={`${c.name}, day ${c.due}`} strong>
              {exact(c.minimum)} a month
            </Row>
          ))}
        </Box>
      )}
    </div>
  );
};
