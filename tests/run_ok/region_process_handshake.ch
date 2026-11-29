SYNMODE Base = MODULE SPEC
  GRANT Produce, Consume;
  DCL Value INT INIT := 0;
  DCL Started EVENT;
  DCL Ready EVENT;
  Produce: PROC(n INT) END Produce;
  Consume: PROC() RETURNS(INT) END Consume;
END Base;

SYNMODE Base = MODULE BODY
  Produce: PROC(n INT);
    DELAY Started;
    Value := n;
    CONTINUE Ready;
  END Produce;
  Consume: PROC() RETURNS(INT);
    CONTINUE Started;
    DELAY Ready;
    RETURN Value;
  END Consume;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  Producer: PROCESS();
    r.Produce(7);
  END Producer;
  Consumer: PROCESS();
    ASSERT r.Consume() = 7;
  END Consumer;
  START Producer();
  START Consumer();
  WRITELINE("region handshake ok");
END M;
