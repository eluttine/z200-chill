SYNMODE Base = MODULE SPEC
  GRANT Put, Get, Wait;
  DCL Value INT INIT := 0;
  DCL Ready EVENT;
  Put: PROC(n INT) END Put;
  Get: PROC() RETURNS(INT) END Get;
  Wait: PROC() END Wait;
END Base;

SYNMODE Base = MODULE BODY
  Put: PROC(n INT);
    Value := n;
    CONTINUE Ready;
  END Put;
  Get: PROC() RETURNS(INT);
    RETURN Value;
  END Get;
  Wait: PROC();
    DELAY Ready;
  END Wait;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  Producer: PROCESS();
    r.Put(7);
  END Producer;
  Consumer: PROCESS();
    DCL v INT;
    v := r.Get();
    IF v = 0 THEN
      r.Wait();
    FI;
    ASSERT r.Get() = 7;
  END Consumer;
  START Producer();
  START Consumer();
  WRITELINE("region event2 ok");
END M;
