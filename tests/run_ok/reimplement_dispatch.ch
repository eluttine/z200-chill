SYNMODE Base = MODULE SPEC
  GRANT Value, Inc;
  DCL Value INT;
  Inc: PROC() END Inc;
END Base;

SYNMODE Base = MODULE BODY
  Inc: PROC();
    Value +:= 1;
  END Inc;
END Base;

SYNMODE Derived = MODULE SPEC BASED_ON Base
  GRANT Value, Inc;
  Inc: PROC() REIMPLEMENT END Inc;
END Derived;

SYNMODE Derived = MODULE BODY BASED_ON Base
  Inc: PROC() REIMPLEMENT;
    Base!Inc();
    Value +:= 10;
  END Inc;
END Derived;

M: MODULE
  SEIZE Derived;
  DCL d Derived;
  d.Value := 0;
  d.Inc();
  WRITELINE("reimplement ok");
END M;
